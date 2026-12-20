use std::time::Duration;

use reqwest::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION};
use reqwest::multipart::Form;
use reqwest::{redirect, Client, Method, RequestBuilder, Response};
use serde_json::Value;
use url::Url;

use crate::config::Config;
use crate::problem::Problem;

const WORKSPACE_HEADER: HeaderName = HeaderName::from_static("x-workspace");
const IDLE_CONNECTIONS: usize = 32;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const LONGEST_ID: usize = 64;

#[derive(Clone)]
pub struct Credentials {
    authorization: HeaderValue,
    workspace: Option<HeaderValue>,
}

impl Credentials {
    pub fn new(key: &str, workspace: Option<&str>) -> Option<Self> {
        let key = key.trim();
        if key.is_empty() {
            return None;
        }
        let mut authorization = HeaderValue::from_str(&format!("Bearer {key}")).ok()?;
        authorization.set_sensitive(true);
        let workspace = match workspace.map(str::trim).filter(|workspace| !workspace.is_empty()) {
            Some(workspace) => Some(HeaderValue::from_str(workspace).ok()?),
            None => None,
        };
        Some(Self { authorization, workspace })
    }

    pub fn from_headers(headers: &HeaderMap) -> Option<Self> {
        let key = headers.get(AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")?;
        let workspace = headers.get(&WORKSPACE_HEADER).and_then(|value| value.to_str().ok());
        Self::new(key, workspace)
    }
}

#[derive(Clone)]
pub struct Api {
    client: Client,
    base: Url,
}

pub struct Session {
    api: Api,
    credentials: Credentials,
}

fn is_safe_segment(segment: &str) -> bool {
    (1..=LONGEST_ID).contains(&segment.len()) && segment.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn http_client(timeout: Duration) -> reqwest::Result<Client> {
    Client::builder()
        .user_agent(concat!("typserif-mcp/", env!("CARGO_PKG_VERSION")))
        .redirect(redirect::Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(timeout)
        .pool_max_idle_per_host(IDLE_CONNECTIONS)
        .tcp_nodelay(true)
        .build()
}

pub fn versioned(server: &Url, path: &[&str]) -> Result<Url, Problem> {
    if let Some(segment) = path.iter().find(|segment| !is_safe_segment(segment)) {
        return Err(Problem::new(format!("'{segment}' is not a valid id")));
    }
    let mut url = server.clone();
    url.path_segments_mut().map_err(|()| Problem::new("The Typserif address cannot be used"))?.pop_if_empty().push("v1").extend(path);
    Ok(url)
}

impl Api {
    pub fn new(config: &Config) -> anyhow::Result<Self> {
        Ok(Self { client: http_client(config.timeout)?, base: config.typserif_url.clone() })
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    pub fn base(&self) -> &Url {
        &self.base
    }

    pub fn session(&self, credentials: Credentials) -> Session {
        Session { api: self.clone(), credentials }
    }

    fn address(&self, path: &[&str]) -> Result<Url, Problem> {
        versioned(&self.base, path)
    }
}

impl Session {
    fn request(&self, method: Method, path: &[&str]) -> Result<RequestBuilder, Problem> {
        let request = self.api.client.request(method, self.api.address(path)?).header(AUTHORIZATION, self.credentials.authorization.clone());
        Ok(match &self.credentials.workspace {
            Some(workspace) => request.header(WORKSPACE_HEADER, workspace.clone()),
            None => request,
        })
    }

    async fn send(request: RequestBuilder) -> Result<Response, Problem> {
        let response = request.send().await?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        Err(Problem::from_answer(status, &response.text().await.unwrap_or_default()))
    }

    async fn json(request: RequestBuilder) -> Result<Value, Problem> {
        let body = Self::send(request).await?.bytes().await?;
        if body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&body).map_err(|_| Problem::new("Typserif did not answer with data. The file may not be a text file."))
    }

    pub async fn get(&self, path: &[&str]) -> Result<Value, Problem> {
        Self::json(self.request(Method::GET, path)?).await
    }

    pub async fn get_with(&self, path: &[&str], query: &[(&str, &str)]) -> Result<Value, Problem> {
        Self::json(self.request(Method::GET, path)?.query(query)).await
    }

    pub async fn change(&self, method: Method, path: &[&str], body: &Value) -> Result<Value, Problem> {
        Self::json(self.request(method, path)?.json(body)).await
    }

    pub async fn post(&self, path: &[&str], body: &Value) -> Result<Value, Problem> {
        self.change(Method::POST, path, body).await
    }

    pub async fn patch(&self, path: &[&str], body: &Value) -> Result<Value, Problem> {
        self.change(Method::PATCH, path, body).await
    }

    pub async fn delete(&self, path: &[&str]) -> Result<Value, Problem> {
        Self::json(self.request(Method::DELETE, path)?).await
    }

    pub async fn render(&self, path: &[&str], body: &Value) -> Result<Vec<u8>, Problem> {
        Ok(Self::send(self.request(Method::POST, path)?.json(body)).await?.bytes().await?.to_vec())
    }

    pub async fn upload(&self, path: &[&str], query: &[(&str, &str)], form: Form) -> Result<Value, Problem> {
        Self::json(self.request(Method::POST, path)?.query(query).multipart(form)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api(base: &str) -> Api {
        Api { client: Client::new(), base: Url::parse(base).unwrap() }
    }

    #[test]
    fn addresses_keep_the_folder_of_the_server() {
        assert_eq!(api("https://example.com/typst/").address(&["documents", "a-1"]).unwrap().as_str(), "https://example.com/typst/v1/documents/a-1");
        assert_eq!(api("https://example.com").address(&["me"]).unwrap().as_str(), "https://example.com/v1/me");
    }

    #[test]
    fn ids_cannot_reach_other_addresses() {
        for id in ["..", "../keys", "a/b", "a?b=c", "", "%2e%2e", "a#b"] {
            assert!(api("https://example.com").address(&["documents", id]).is_err(), "{id}");
        }
    }

    #[test]
    fn credentials_come_from_a_bearer_header() {
        let mut headers = HeaderMap::new();
        assert!(Credentials::from_headers(&headers).is_none());
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Basic abc"));
        assert!(Credentials::from_headers(&headers).is_none());
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Bearer td_key"));
        headers.insert(WORKSPACE_HEADER, HeaderValue::from_static("team"));
        let found = Credentials::from_headers(&headers).unwrap();
        assert_eq!(found.authorization, "Bearer td_key");
        assert!(found.authorization.is_sensitive() && found.workspace.is_some());
    }
}
