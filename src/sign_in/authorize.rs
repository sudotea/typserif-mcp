use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::Form;
use serde::{Deserialize, Serialize};
use url::Url;

use super::approvals::Approval;
use super::clients::{may_return_to, Client};
use super::page::{self, CodeForm};
use super::seal::{fingerprint, Purpose};
use super::{SharedSignIn, SignIn};
use crate::connection::exchange;

const REQUEST_LIFETIME: Duration = Duration::from_secs(20 * 60);
const CODE_LENGTH: usize = 8;
const CHALLENGE_LENGTH: usize = 43;
const LONGEST_STATE: usize = 2000;

#[derive(Deserialize)]
pub struct Parameters {
    client_id: Option<String>,
    redirect_uri: Option<String>,
    response_type: Option<String>,
    code_challenge: Option<String>,
    code_challenge_method: Option<String>,
    resource: Option<String>,
    state: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct PendingRequest {
    app: String,
    client: String,
    address: String,
    challenge: String,
    state: Option<String>,
}

#[derive(Deserialize)]
pub struct EnteredCode {
    request: String,
    code: String,
}

fn origin(address: &str) -> String {
    Url::parse(address).map(|url| url.origin().ascii_serialization()).unwrap_or_default()
}

fn returning(sign_in: &SignIn, address: &str, state: Option<&str>, answer: &[(&str, &str)]) -> Response {
    let Ok(mut url) = Url::parse(address) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    {
        let mut query = url.query_pairs_mut();
        query.extend_pairs(answer);
        if let Some(state) = state {
            query.append_pair("state", state);
        }
        query.append_pair("iss", &sign_in.issuer());
    }
    ([(header::CACHE_CONTROL, "no-store"), (header::REFERRER_POLICY, "no-referrer")], Redirect::to(url.as_str())).into_response()
}

fn show_form(sign_in: &SignIn, status: StatusCode, pending: &PendingRequest, request: &str, problem: Option<&str>) -> Response {
    let nonce = sign_in.sealer.random_text().unwrap_or_default();
    let form = CodeForm { app: &pending.app, returns_to: &origin(&pending.address), connect_page: sign_in.connect_page.as_str(), request, problem, nonce: &nonce };
    page::code_form(status, &form)
}

fn stopped(sign_in: &SignIn, message: &str) -> Response {
    page::stopped(message, &sign_in.sealer.random_text().unwrap_or_default())
}

pub async fn ask_for_code(State(sign_in): State<SharedSignIn>, Query(parameters): Query<Parameters>) -> Response {
    let client_id = parameters.client_id.unwrap_or_default();
    let Some(client) = sign_in.sealer.open::<Client>(Purpose::Client, &client_id) else {
        return stopped(&sign_in, "The app is not registered here. Remove the connection in the app and add it again.");
    };
    let address = parameters.redirect_uri.unwrap_or_default();
    if !client.registered(&address) || may_return_to(&address, &sign_in.hosts).is_none() {
        return stopped(&sign_in, "The app asked to send you to an address that is not allowed.");
    }

    let state = parameters.state;
    let refuse = |error: &str, description: &str| returning(&sign_in, &address, state.as_deref(), &[("error", error), ("error_description", description)]);
    if state.as_ref().is_some_and(|state| state.len() > LONGEST_STATE) {
        return stopped(&sign_in, "The app sent a request that is too long.");
    }
    if parameters.response_type.as_deref() != Some("code") {
        return refuse("unsupported_response_type", "Only the code response type is supported");
    }
    let challenge = parameters.code_challenge.unwrap_or_default();
    if parameters.code_challenge_method.as_deref() != Some("S256") || challenge.len() != CHALLENGE_LENGTH {
        return refuse("invalid_request", "PKCE with S256 is required");
    }
    if parameters.resource.is_some_and(|resource| !sign_in.is_this_server(&resource)) {
        return refuse("invalid_target", "This server only signs in to itself");
    }

    let pending = PendingRequest { app: client.name, client: fingerprint(&client_id), address: address.clone(), challenge, state: state.clone() };
    match sign_in.sealer.seal(Purpose::Request, &pending, REQUEST_LIFETIME) {
        Some(request) => show_form(&sign_in, StatusCode::OK, &pending, &request, None),
        None => refuse("server_error", "The request could not be prepared"),
    }
}

pub async fn use_code(State(sign_in): State<SharedSignIn>, Form(entered): Form<EnteredCode>) -> Response {
    let Some(pending) = sign_in.sealer.open::<PendingRequest>(Purpose::Request, &entered.request) else {
        return stopped(&sign_in, "This page was open for too long. Start again in the app.");
    };
    let again = |status: StatusCode, problem: &str| show_form(&sign_in, status, &pending, &entered.request, Some(problem));
    let typed: String = entered.code.chars().filter(char::is_ascii_alphanumeric).map(|character| character.to_ascii_uppercase()).collect();
    if typed.len() != CODE_LENGTH {
        return again(StatusCode::BAD_REQUEST, "Codes have 8 letters and numbers, such as XXXX-XXXX.");
    }
    let connection = match exchange(&sign_in.client, &sign_in.typserif, &typed).await {
        Ok(connection) => connection,
        Err(problem) => return again(problem.status.and_then(|status| StatusCode::from_u16(status.as_u16()).ok()).unwrap_or(StatusCode::BAD_GATEWAY), &problem.message),
    };

    let approval = Approval { key: connection.key, scopes: connection.scopes, client: pending.client.clone(), address: pending.address.clone(), challenge: pending.challenge.clone() };
    let code = sign_in.sealer.random_text().filter(|code| sign_in.approvals.add(code, approval));
    let state = pending.state.as_deref();
    match code {
        Some(code) => {
            tracing::info!(app = %pending.app, returns_to = %origin(&pending.address), "App connected");
            returning(&sign_in, &pending.address, state, &[("code", &code)])
        }
        None => returning(&sign_in, &pending.address, state, &[("error", "temporarily_unavailable")]),
    }
}
