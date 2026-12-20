mod approvals;
mod authorize;
pub mod clients;
mod page;
mod seal;
mod token;

use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use reqwest::Client;
use serde_json::{json, Value};
use url::Url;

use crate::api::Api;
use crate::connection::connect_page;
use approvals::Approvals;
use seal::{Purpose, Sealer};

const LARGEST_REQUEST: usize = 64 * 1024;

#[derive(Clone)]
pub struct SignInOptions {
    pub public_url: Url,
    pub typserif_page: Url,
    pub secret: String,
    pub hosts: Vec<String>,
}

pub struct SignIn {
    sealer: Sealer,
    approvals: Approvals,
    api: Api,
    client: Client,
    typserif: Url,
    public_url: Url,
    connect_page: Url,
    hosts: Vec<String>,
}

pub type SharedSignIn = Arc<SignIn>;

impl SignIn {
    pub fn new(options: &SignInOptions, api: Api) -> anyhow::Result<SharedSignIn> {
        Ok(Arc::new(Self {
            sealer: Sealer::new(&options.secret)?,
            approvals: Approvals::default(),
            client: api.client().clone(),
            typserif: api.base().clone(),
            api,
            public_url: options.public_url.clone(),
            connect_page: connect_page(&options.typserif_page)?,
            hosts: options.hosts.clone(),
        }))
    }

    fn issuer(&self) -> String {
        self.public_url.origin().ascii_serialization()
    }

    fn resource(&self) -> String {
        format!("{}/mcp", self.issuer())
    }

    fn is_this_server(&self, resource: &str) -> bool {
        let resource = resource.trim_end_matches('/');
        resource == self.resource() || resource == self.issuer()
    }

    pub fn key_in(&self, token: &str) -> Option<String> {
        self.sealer.open::<token::Access>(Purpose::Access, token).map(|access| access.key)
    }

    pub fn challenge(&self, has_token: bool) -> String {
        let reason = if has_token { "error=\"invalid_token\", " } else { "" };
        format!("Bearer {reason}resource_metadata=\"{}/.well-known/oauth-protected-resource/mcp\"", self.issuer())
    }
}

async fn describe_resource(State(sign_in): State<SharedSignIn>) -> Json<Value> {
    Json(json!({
        "resource": sign_in.resource(),
        "resource_name": "Typserif",
        "authorization_servers": [sign_in.issuer()],
        "bearer_methods_supported": ["header"],
    }))
}

async fn describe_sign_in(State(sign_in): State<SharedSignIn>) -> Json<Value> {
    let issuer = sign_in.issuer();
    Json(json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}/authorize"),
        "token_endpoint": format!("{issuer}/token"),
        "registration_endpoint": format!("{issuer}/register"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "authorization_response_iss_parameter_supported": true,
    }))
}

pub fn routes(sign_in: SharedSignIn) -> Router {
    Router::new()
        .route("/.well-known/oauth-protected-resource", get(describe_resource))
        .route("/.well-known/oauth-protected-resource/mcp", get(describe_resource))
        .route("/.well-known/oauth-authorization-server", get(describe_sign_in))
        .route("/register", post(clients::register))
        .route("/authorize", get(authorize::ask_for_code).post(authorize::use_code))
        .route("/token", post(token::give_tokens))
        .layer(DefaultBodyLimit::max(LARGEST_REQUEST))
        .with_state(sign_in)
}
