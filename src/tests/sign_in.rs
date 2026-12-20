use base64::{engine::general_purpose::URL_SAFE_NO_PAD as BASE64, Engine as _};
use ring::digest::{digest, SHA256};
use url::form_urlencoded;

use super::*;

const RETURN_TO: &str = "https://chatgpt.com/connector/oauth/abc";
const VERIFIER: &str = "a-verifier-that-is-long-enough-for-the-standard-0123";

struct Answer {
    status: StatusCode,
    location: Option<Url>,
    headers: axum::http::HeaderMap,
    body: String,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_default()
    }

    fn returned(&self, name: &str) -> Option<String> {
        self.location.as_ref()?.query_pairs().find(|(key, _)| key == name).map(|(_, value)| value.into_owned())
    }
}

fn encoded(fields: &[(&str, &str)]) -> String {
    form_urlencoded::Serializer::new(String::new()).extend_pairs(fields).finish()
}

impl TestServer {
    async fn request(&self, method: &str, path: &str, content_type: &str, body: String) -> Answer {
        let request = Request::builder().method(method).uri(path).header("Host", "mcp.example.com").header("Content-Type", content_type).body(Body::from(body)).unwrap();
        let response = self.router.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let body = to_bytes(body, LARGEST_ANSWER).await.unwrap();
        let location = parts.headers.get("location").map(|value| Url::parse(value.to_str().unwrap()).unwrap());
        Answer { status: parts.status, location, headers: parts.headers, body: String::from_utf8(body.to_vec()).unwrap() }
    }

    async fn form(&self, path: &str, fields: &[(&str, &str)]) -> Answer {
        self.request("POST", path, "application/x-www-form-urlencoded", encoded(fields)).await
    }

    async fn register(&self, address: &str) -> Answer {
        let body = json!({ "client_name": "ChatGPT <b>", "redirect_uris": [address] });
        self.request("POST", "/register", "application/json", body.to_string()).await
    }

    async fn client_id(&self) -> String {
        self.register(RETURN_TO).await.json()["client_id"].as_str().unwrap().to_string()
    }

    async fn authorize(&self, client_id: &str, changes: &[(&str, &str)]) -> Answer {
        let challenge = BASE64.encode(digest(&SHA256, VERIFIER.as_bytes()));
        let mut fields = vec![
            ("client_id", client_id),
            ("redirect_uri", RETURN_TO),
            ("response_type", "code"),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("resource", "https://mcp.example.com/mcp"),
            ("state", "a state&more"),
        ];
        for (name, value) in changes {
            fields.retain(|(known, _)| known != name);
            fields.push((name, value));
        }
        self.request("GET", &format!("/authorize?{}", encoded(&fields)), "text/plain", String::new()).await
    }

    async fn approved_code(&self, client_id: &str, typed: &str) -> String {
        let page = self.authorize(client_id, &[]).await;
        let answer = self.form("/authorize", &[("request", hidden_request(&page)), ("code", typed)]).await;
        answer.returned("code").unwrap_or_else(|| panic!("no code: {} {}", answer.status, answer.body))
    }

    async fn tokens(&self, client_id: &str, code: &str, verifier: &str) -> Answer {
        let fields = [("grant_type", "authorization_code"), ("client_id", client_id), ("code", code), ("redirect_uri", RETURN_TO), ("code_verifier", verifier)];
        self.form("/token", &fields).await
    }
}

fn hidden_request(page: &Answer) -> &str {
    page.body.split("name=\"request\" value=\"").nth(1).unwrap_or_else(|| panic!("no form in {}", page.body)).split('"').next().unwrap()
}

#[tokio::test]
async fn an_app_signs_in_and_uses_the_key_of_the_person() {
    let server = TestServer::start(&Scope::ALL).await;
    let refused = server.request("POST", "/mcp", "application/json", String::new()).await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
    let pointer = "https://mcp.example.com/.well-known/oauth-protected-resource/mcp";
    assert_eq!(refused.headers["www-authenticate"], format!("Bearer resource_metadata=\"{pointer}\""));
    let resource = server.request("GET", "/.well-known/oauth-protected-resource/mcp", "", String::new()).await.json();
    assert_eq!((&resource["resource"], &resource["authorization_servers"][0]), (&json!("https://mcp.example.com/mcp"), &json!(PUBLIC_URL)));
    let described = server.request("GET", "/.well-known/oauth-authorization-server", "", String::new()).await.json();
    assert_eq!(described["token_endpoint"], "https://mcp.example.com/token");

    let client_id = server.client_id().await;
    let page = server.authorize(&client_id, &[]).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.body.contains("https://chatgpt.com") && page.body.contains("https://typst.example.com/connect") && page.body.contains("ChatGPT &lt;b&gt;"));
    let policy = page.headers["content-security-policy"].to_str().unwrap();
    assert!(policy.contains("frame-ancestors 'none'") && policy.contains("form-action 'self' https://chatgpt.com"));

    let wrong = server.form("/authorize", &[("request", hidden_request(&page)), ("code", "BADCODE2")]).await;
    assert!(wrong.status == StatusCode::UNAUTHORIZED && wrong.body.contains("This code is wrong"));
    let back = server.form("/authorize", &[("request", hidden_request(&page)), ("code", "good-code")]).await;
    assert_eq!(back.status, StatusCode::SEE_OTHER);
    assert!(back.location.as_ref().unwrap().as_str().starts_with(RETURN_TO));
    assert_eq!((back.returned("state").as_deref(), back.returned("iss").as_deref()), (Some("a state&more"), Some(PUBLIC_URL)));

    let code = back.returned("code").unwrap();
    let given = server.tokens(&client_id, &code, VERIFIER).await;
    assert_eq!((given.status, &given.json()["scope"]), (StatusCode::OK, &json!("read edit")));
    assert!(!given.body.contains("td_editor") && given.headers["cache-control"] == "no-store");
    let access = given.json()["access_token"].as_str().unwrap().to_string();
    assert!(server.tools(&access).await.contains(&"edit_text".to_string()));
    assert!(server.typserif.received("GET /v1/me").iter().all(|request| request.authorization == "Bearer td_editor"));

    assert_eq!(server.tokens(&client_id, &code, VERIFIER).await.json()["error"], "invalid_grant");
    let refresh = given.json()["refresh_token"].as_str().unwrap().to_string();
    let renewed = server.form("/token", &[("grant_type", "refresh_token"), ("client_id", &client_id), ("refresh_token", &refresh)]).await;
    assert!(renewed.json()["access_token"].is_string());
    for wrong_use in [refresh.as_str(), "nonsense"] {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        assert_eq!(server.send(Some(wrong_use), &[], request).await.0, StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn a_stolen_code_is_worthless() {
    let server = TestServer::start(&Scope::ALL).await;
    let client_id = server.client_id().await;
    let code = server.approved_code(&client_id, "good-code").await;
    let guessed = server.tokens(&client_id, &code, "another-verifier-that-is-long-enough-0123456789").await;
    assert_eq!(guessed.json()["error"], "invalid_grant");
    assert_eq!(server.tokens(&client_id, &code, VERIFIER).await.json()["error"], "invalid_grant");

    let code = server.approved_code(&client_id, "good-code").await;
    let other_client = server.client_id().await;
    assert_eq!(server.tokens(&other_client, &code, VERIFIER).await.json()["error"], "invalid_grant");
}

#[tokio::test]
async fn unknown_apps_and_addresses_are_stopped() {
    let server = TestServer::start(&Scope::ALL).await;
    assert_eq!(server.register("https://evil.example.com/").await.status, StatusCode::BAD_REQUEST);
    let client_id = server.client_id().await;
    for (name, value) in [("client_id", "made up"), ("redirect_uri", "https://evil.example.com/"), ("redirect_uri", "https://chatgpt.com/other")] {
        let answer = server.authorize(&client_id, &[(name, value)]).await;
        assert!(answer.status == StatusCode::BAD_REQUEST && answer.location.is_none(), "{name}");
    }
    for (name, value) in [("code_challenge_method", "plain"), ("code_challenge", ""), ("response_type", "token"), ("resource", "https://other.example.com/mcp")] {
        let answer = server.authorize(&client_id, &[(name, value)]).await;
        assert!(answer.returned("error").is_some() && answer.returned("code").is_none(), "{name}");
    }
    assert!(server.typserif.received("POST /v1/connect").is_empty());
}

#[tokio::test]
async fn a_removed_key_ends_the_connection() {
    let server = TestServer::start(&Scope::ALL).await;
    let client_id = server.client_id().await;
    let code = server.approved_code(&client_id, "GONE-CODE").await;
    let refresh = server.tokens(&client_id, &code, VERIFIER).await.json()["refresh_token"].as_str().unwrap().to_string();
    let renewed = server.form("/token", &[("grant_type", "refresh_token"), ("client_id", &client_id), ("refresh_token", &refresh)]).await;
    assert_eq!(renewed.json()["error"], "invalid_grant");
}
