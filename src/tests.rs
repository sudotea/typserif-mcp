use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;
use tower::ServiceExt;
use url::Url;

use crate::api::{Api, Credentials};
use crate::config::{Config, HttpOptions, Transport};
use crate::http;
use crate::scopes::Scope;
use crate::server::TypserifServer;
use crate::sign_in::SignInOptions;

mod sign_in;

const LARGEST_ANSWER: usize = 1024 * 1024;
const PUBLIC_URL: &str = "https://mcp.example.com";

#[derive(Debug, Clone)]
struct Received {
    route: String,
    authorization: String,
    body: Value,
}

#[derive(Clone, Default)]
struct FakeTypserif {
    received: Arc<Mutex<Vec<Received>>>,
}

impl FakeTypserif {
    fn received(&self, route: &str) -> Vec<Received> {
        self.received.lock().unwrap().iter().filter(|request| request.route == route).cloned().collect()
    }
}

async fn answer(State(typserif): State<FakeTypserif>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let body = to_bytes(body, LARGEST_ANSWER).await.unwrap();
    let route = format!("{} {}", parts.method, parts.uri.path());
    let authorization = parts.headers.get("authorization").and_then(|value| value.to_str().ok()).unwrap_or_default().to_string();
    let received = Received { route: route.clone(), authorization: authorization.clone(), body: serde_json::from_slice(&body).unwrap_or_default() };
    typserif.received.lock().unwrap().push(received);
    let is_reader = authorization.contains("td_reader");
    match (route.as_str(), typserif.received(&route).len()) {
        ("POST /v1/connect", _) if typserif.received(&route).last().is_some_and(|request| request.body["code"] == "GOODCODE") => {
            let connection = json!({ "key": "td_editor", "name": "ChatGPT", "username": "alice", "scopes": ["read", "edit"], "expires_at": null });
            (StatusCode::CREATED, Json(connection)).into_response()
        }
        ("POST /v1/connect", _) if typserif.received(&route).last().is_some_and(|request| request.body["code"] == "GONECODE") => {
            let connection = json!({ "key": "td_removed", "name": "ChatGPT", "username": "alice", "scopes": ["read"], "expires_at": null });
            (StatusCode::CREATED, Json(connection)).into_response()
        }
        ("POST /v1/connect", _) => (StatusCode::UNAUTHORIZED, "This code is wrong").into_response(),
        ("GET /v1/me", _) if authorization.contains("removed") => (StatusCode::UNAUTHORIZED, "Invalid API key").into_response(),
        ("GET /v1/me", _) => {
            let scopes = if is_reader { json!(["read"]) } else { json!(["read", "edit", "git"]) };
            Json(json!({ "username": "alice", "key": { "usable_scopes": scopes } })).into_response()
        }
        ("GET /v1/documents/one", 1) => Json(json!({ "content": "one two", "hash": "first" })).into_response(),
        ("GET /v1/documents/one", _) => Json(json!({ "content": "zero one two", "hash": "second" })).into_response(),
        ("PATCH /v1/documents/one/text", 1) => (StatusCode::CONFLICT, Json(json!({ "error": "Changed", "hash": "second" }))).into_response(),
        ("PATCH /v1/documents/one/text", _) => Json(json!({ "id": "one", "hash": "third" })).into_response(),
        ("POST /v1/documents/one/check", _) => Json(json!({ "valid": true, "pages": 1 })).into_response(),
        ("GET /v1/projects/thesis", _) => Json(json!({ "files": [{ "id": "file-1", "path": "main.typ", "kind": "text" }] })).into_response(),
        ("GET /v1/projects/thesis/files/file-1", _) => Json(json!({ "content": "= Thesis", "hash": "abc" })).into_response(),
        _ => (StatusCode::NOT_FOUND, "Document not found").into_response(),
    }
}

struct TestServer {
    typserif: FakeTypserif,
    router: Router,
}

impl TestServer {
    async fn start(scopes: &[Scope]) -> Self {
        let typserif = FakeTypserif::default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let typserif_url = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let fake = Router::new().fallback(answer).with_state(typserif.clone());
        tokio::spawn(async move { axum::serve(listener, fake).await });

        let sign_in = SignInOptions {
            public_url: Url::parse(PUBLIC_URL).unwrap(),
            typserif_page: Url::parse("https://typst.example.com").unwrap(),
            secret: "a secret for tests that is long enough".to_string(),
            hosts: vec!["chatgpt.com".to_string()],
        };
        let options = HttpOptions { address: String::new(), allowed_hosts: Vec::new(), allowed_origins: Vec::new(), max_body_bytes: LARGEST_ANSWER, sign_in: Some(sign_in) };
        let config = Config { typserif_url, timeout: Duration::from_secs(5), scopes: scopes.to_vec(), transport: Transport::Http(Box::new(options.clone())) };
        let server = TypserifServer::new(Api::new(&config).unwrap(), config.scopes, None);
        Self { typserif, router: http::router(server, &options, CancellationToken::new()).unwrap() }
    }

    async fn send(&self, key: Option<&str>, headers: &[(&str, &str)], body: Value) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/mcp")
            .header("Host", "localhost")
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", "2025-06-18");
        if let Some(key) = key {
            request = request.header("Authorization", format!("Bearer {key}"));
        }
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = self.router.clone().oneshot(request.body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), LARGEST_ANSWER).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap_or_default())
    }

    async fn call(&self, key: &str, tool: &str, arguments: Value) -> Value {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": arguments } });
        let (status, answer) = self.send(Some(key), &[], request).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        answer
    }

    async fn tools(&self, key: &str) -> Vec<String> {
        let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
        let (_, answer) = self.send(Some(key), &[], request).await;
        let tools = answer["result"]["tools"].as_array().unwrap_or_else(|| panic!("no tools in {answer}"));
        tools.iter().map(|tool| tool["name"].as_str().unwrap().to_string()).collect()
    }
}

fn said(answer: &Value) -> Value {
    serde_json::from_str(answer["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
}

#[tokio::test]
async fn requests_without_a_key_are_refused() {
    let server = TestServer::start(&Scope::ALL).await;
    let (status, _) = server.send(None, &[], json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(server.typserif.received.lock().unwrap().is_empty());
}

#[tokio::test]
async fn web_pages_cannot_call_the_server() {
    let server = TestServer::start(&Scope::ALL).await;
    let request = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    let (status, _) = server.send(Some("td_editor"), &[("Origin", "https://example.com")], request).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn each_key_sees_its_own_tools() {
    let server = TestServer::start(&Scope::ALL).await;
    let (reader, editor) = (server.tools("td_reader").await, server.tools("td_editor").await);
    assert!(reader.contains(&"read_text".to_string()) && !reader.contains(&"edit_text".to_string()));
    assert!(editor.contains(&"edit_text".to_string()) && editor.contains(&"git_push".to_string()));
    assert!(!editor.contains(&"add_comment".to_string()));
}

#[tokio::test]
async fn tools_that_are_left_out_cannot_be_called() {
    let server = TestServer::start(&[Scope::Read]).await;
    assert!(!server.tools("td_editor").await.contains(&"edit_text".to_string()));
    let answer = server.call("td_editor", "edit_text", json!({ "document_id": "one", "edits": [] })).await;
    assert!(answer["error"].is_object(), "{answer}");
    assert!(server.typserif.received("PATCH /v1/documents/one/text").is_empty());
}

#[tokio::test]
async fn edits_follow_text_that_moved() {
    let server = TestServer::start(&Scope::ALL).await;
    let arguments = json!({ "document_id": "one", "edits": [{ "old_text": "two", "new_text": "2" }] });
    let answer = server.call("td_editor", "edit_text", arguments).await;
    assert_eq!(said(&answer), json!({ "saved": true, "hash": "third", "check": { "valid": true, "pages": 1 } }));
    let sent = server.typserif.received("PATCH /v1/documents/one/text");
    assert_eq!((&sent[0].body["edits"][0]["from"], &sent[1].body["edits"][0]["from"]), (&json!(4), &json!(9)));
    assert!(sent.iter().all(|request| request.authorization == "Bearer td_editor"));
}

#[tokio::test]
async fn project_files_are_found_by_path() {
    let server = TestServer::start(&Scope::ALL).await;
    let answer = server.call("td_reader", "read_text", json!({ "project_id": "thesis", "file": "main.typ" })).await;
    assert_eq!(answer["result"]["content"][1]["text"], "= Thesis");
    let missing = server.call("td_reader", "read_text", json!({ "project_id": "thesis", "file": "other.typ" })).await;
    assert_eq!(missing["result"]["isError"], true);
    assert!(missing["result"]["content"][0]["text"].as_str().unwrap().contains("main.typ"));
}

#[tokio::test]
async fn problems_are_explained_to_the_agent() {
    let server = TestServer::start(&Scope::ALL).await;
    let answer = server.call("td_reader", "read_text", json!({ "document_id": "unknown" })).await;
    assert_eq!(answer["result"]["isError"], true);
    assert!(answer["result"]["content"][0]["text"].as_str().unwrap().contains("Document not found"));
    let outside = server.call("td_reader", "read_text", json!({ "document_id": "../keys" })).await;
    assert_eq!(outside["result"]["content"][0]["text"], "'../keys' is not a valid id");
}

#[test]
fn credentials_need_a_usable_key() {
    assert!(Credentials::new("  ", None).is_none());
    assert!(Credentials::new("two\nlines", None).is_none());
}
