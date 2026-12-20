use std::time::Duration;

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::{Form, Json};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::seal::{fingerprint, Purpose};
use super::{SharedSignIn, SignIn};
use crate::api::Credentials;

const ACCESS_LIFETIME: Duration = Duration::from_secs(60 * 60);
const REFRESH_LIFETIME: Duration = Duration::from_secs(90 * 24 * 60 * 60);
const SHORTEST_VERIFIER: usize = 43;

#[derive(Deserialize)]
pub struct TokenRequest {
    grant_type: Option<String>,
    client_id: Option<String>,
    code: Option<String>,
    redirect_uri: Option<String>,
    code_verifier: Option<String>,
    refresh_token: Option<String>,
    resource: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Access {
    pub key: String,
    client: String,
}

fn refused(status: StatusCode, error: &str, description: &str) -> Response {
    (status, [(header::CACHE_CONTROL, "no-store")], Json(json!({ "error": error, "error_description": description }))).into_response()
}

fn invalid_grant(description: &str) -> Response {
    refused(StatusCode::BAD_REQUEST, "invalid_grant", description)
}

fn tokens(sign_in: &SignIn, access: &Access, scopes: Option<&[String]>) -> Response {
    let sealed = |purpose, lifetime| sign_in.sealer.seal(purpose, access, lifetime);
    let (Some(access_token), Some(refresh_token)) = (sealed(Purpose::Access, ACCESS_LIFETIME), sealed(Purpose::Refresh, REFRESH_LIFETIME)) else {
        return refused(StatusCode::INTERNAL_SERVER_ERROR, "server_error", "The tokens could not be prepared");
    };
    let mut answer = json!({
        "access_token": access_token,
        "token_type": "Bearer",
        "expires_in": ACCESS_LIFETIME.as_secs(),
        "refresh_token": refresh_token,
    });
    if let Some(scopes) = scopes {
        answer["scope"] = json!(scopes.join(" "));
    }
    ([(header::CACHE_CONTROL, "no-store")], Json(answer)).into_response()
}

fn exchange_code(sign_in: &SignIn, request: &TokenRequest, client: String) -> Response {
    let Some(approval) = request.code.as_deref().and_then(|code| sign_in.approvals.take(code)) else {
        return invalid_grant("The code is wrong, was already used or has expired");
    };
    let verifier = request.code_verifier.as_deref().unwrap_or_default();
    let is_same_app = approval.client == client && request.redirect_uri.as_deref() == Some(&approval.address);
    if !is_same_app || verifier.len() < SHORTEST_VERIFIER || fingerprint(verifier) != approval.challenge {
        return invalid_grant("The code belongs to another sign-in");
    }
    tokens(sign_in, &Access { key: approval.key, client }, Some(&approval.scopes))
}

async fn refresh(sign_in: &SignIn, request: &TokenRequest, client: String) -> Response {
    let sealed = request.refresh_token.as_deref().unwrap_or_default();
    let Some(access) = sign_in.sealer.open::<Access>(Purpose::Refresh, sealed).filter(|access| access.client == client) else {
        return invalid_grant("The refresh token is wrong or has expired");
    };
    let Some(credentials) = Credentials::new(&access.key, None) else {
        return invalid_grant("The refresh token is wrong");
    };
    match sign_in.api.session(credentials).get(&["me"]).await {
        Ok(_) => tokens(sign_in, &access, None),
        Err(problem) if problem.status == Some(reqwest::StatusCode::UNAUTHORIZED) => invalid_grant("The app was removed in Typserif"),
        Err(_) => refused(StatusCode::SERVICE_UNAVAILABLE, "temporarily_unavailable", "Typserif could not be reached"),
    }
}

pub async fn give_tokens(State(sign_in): State<SharedSignIn>, Form(request): Form<TokenRequest>) -> Response {
    let Some(client) = request.client_id.as_deref().map(fingerprint) else {
        return refused(StatusCode::BAD_REQUEST, "invalid_request", "client_id is missing");
    };
    if request.resource.as_ref().is_some_and(|resource| !sign_in.is_this_server(resource)) {
        return refused(StatusCode::BAD_REQUEST, "invalid_target", "This server only signs in to itself");
    }
    match request.grant_type.as_deref() {
        Some("authorization_code") => exchange_code(&sign_in, &request, client),
        Some("refresh_token") => refresh(&sign_in, &request, client).await,
        _ => refused(StatusCode::BAD_REQUEST, "unsupported_grant_type", "Use authorization_code or refresh_token"),
    }
}
