use std::time::Duration;

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::json;
use url::{Host, Url};

use super::seal::Purpose;
use super::SharedSignIn;

const CLIENT_LIFETIME: Duration = Duration::from_secs(5 * 365 * 24 * 60 * 60);
const MAX_ADDRESSES: usize = 10;
const LONGEST_ADDRESS: usize = 1000;
const LONGEST_NAME: usize = 60;

#[derive(Serialize, Deserialize)]
pub struct Client {
    pub name: String,
    pub addresses: Vec<String>,
}

#[derive(Deserialize)]
pub struct Registration {
    client_name: Option<String>,
    redirect_uris: Vec<String>,
}

pub fn is_this_computer(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(name)) => name == "localhost",
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

pub fn may_return_to(address: &str, hosts: &[String]) -> Option<Url> {
    let url = Url::parse(address).ok().filter(|_| address.len() <= LONGEST_ADDRESS)?;
    let is_plain = url.username().is_empty() && url.password().is_none() && url.fragment().is_none();
    let is_known = url.scheme() == "https" && url.port().is_none() && url.host_str().is_some_and(|host| hosts.iter().any(|known| known == host));
    let is_local = url.scheme() == "http" && is_this_computer(&url);
    (is_plain && (is_known || is_local)).then_some(url)
}

impl Client {
    pub fn registered(&self, address: &str) -> bool {
        self.addresses.iter().any(|known| known == address || same_local_app(known, address))
    }
}

fn same_local_app(known: &str, address: &str) -> bool {
    let (Ok(mut known), Ok(mut address)) = (Url::parse(known), Url::parse(address)) else {
        return false;
    };
    if !is_this_computer(&known) || known.scheme() != "http" {
        return false;
    }
    known.set_port(None).is_ok() && address.set_port(None).is_ok() && known == address
}

fn refused(message: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid_redirect_uri", "error_description": message }))).into_response()
}

pub async fn register(State(sign_in): State<SharedSignIn>, Json(request): Json<Registration>) -> Response {
    if request.redirect_uris.is_empty() || request.redirect_uris.len() > MAX_ADDRESSES {
        return refused("Send between 1 and 10 redirect addresses");
    }
    if !request.redirect_uris.iter().all(|address| may_return_to(address, &sign_in.hosts).is_some()) {
        return refused("This server does not allow signing in to this app. Its administrator can add the app's host to MCP_SIGN_IN_HOSTS.");
    }
    let name: String = request.client_name.unwrap_or_default().chars().filter(|character| !character.is_control()).take(LONGEST_NAME).collect();
    let client = Client { name: name.trim().to_string(), addresses: request.redirect_uris };
    let Some(client_id) = sign_in.sealer.seal(Purpose::Client, &client, CLIENT_LIFETIME) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let answer = json!({
        "client_id": client_id,
        "client_name": client.name,
        "redirect_uris": client.addresses,
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    (StatusCode::CREATED, [(header::CACHE_CONTROL, "no-store")], Json(answer)).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_only_return_to_known_apps() {
        let hosts = ["chatgpt.com".to_string()];
        let allowed = |address: &str| may_return_to(address, &hosts).is_some();
        assert!(allowed("https://chatgpt.com/connector/oauth/abc") && allowed("http://127.0.0.1:5555/callback") && allowed("http://localhost/callback"));
        for address in [
            "https://evil.com/",
            "http://chatgpt.com/",
            "https://chatgpt.com.evil.com/",
            "https://chatgpt.com@evil.com/",
            "https://chatgpt.com:8443/",
            "https://chatgpt.com/#part",
            "https://sub.chatgpt.com/",
            "javascript:alert(1)",
            "https://localhost/",
        ] {
            assert!(!allowed(address), "{address}");
        }
    }

    #[test]
    fn only_local_apps_may_change_their_port() {
        let client = Client { name: String::new(), addresses: vec!["http://127.0.0.1:1000/back".to_string(), "https://chatgpt.com/back".to_string()] };
        assert!(client.registered("http://127.0.0.1:2000/back") && client.registered("https://chatgpt.com/back"));
        assert!(!client.registered("http://127.0.0.1:2000/other") && !client.registered("https://chatgpt.com/back?more") && !client.registered("http://localhost:1000/back"));
    }
}
