use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use crate::api::Credentials;
use crate::config::HttpOptions;
use crate::server::TypserifServer;
use crate::sign_in::{self, SharedSignIn, SignIn};

const KEY_PREFIX: &str = "td_";

fn bearer_token(request: &Request) -> Option<&str> {
    request.headers().get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")
}

fn refused(sign_in: Option<&SignIn>, has_token: bool) -> Response {
    let message = "Send a Typserif API key as Authorization: Bearer <key>";
    let challenge = sign_in.map_or_else(|| "Bearer".to_string(), |sign_in| sign_in.challenge(has_token));
    (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, challenge)], message).into_response()
}

async fn require_key(State(sign_in): State<Option<SharedSignIn>>, mut request: Request, next: Next) -> Response {
    let token = bearer_token(&request).map(str::to_string);
    let is_key = token.as_ref().is_some_and(|token| token.starts_with(KEY_PREFIX));
    if let (Some(sign_in), Some(token), false) = (&sign_in, &token, is_key) {
        let Some(header_value) = sign_in.key_in(token).and_then(|key| HeaderValue::from_str(&format!("Bearer {key}")).ok()) else {
            return refused(Some(sign_in), true);
        };
        request.headers_mut().insert(header::AUTHORIZATION, header_value);
    }
    if Credentials::from_headers(request.headers()).is_none() {
        return refused(sign_in.as_deref(), token.is_some());
    }
    next.run(request).await
}

pub fn router(server: TypserifServer, options: &HttpOptions, stopping: CancellationToken) -> anyhow::Result<Router> {
    let sign_in = options.sign_in.as_ref().map(|chosen| SignIn::new(chosen, server.api().clone())).transpose()?;
    let mut config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_max_request_body_bytes(options.max_body_bytes)
        .with_allowed_origins(options.allowed_origins.clone())
        .enforce_origin_validation()
        .with_cancellation_token(stopping);
    if !options.allowed_hosts.is_empty() {
        config = config.with_allowed_hosts(options.allowed_hosts.clone());
    }
    let service = StreamableHttpService::new(move || Ok(server.clone()), Arc::new(NeverSessionManager::default()), config);
    let mcp = Router::new().route_service("/mcp", service).layer(middleware::from_fn_with_state(sign_in.clone(), require_key));
    let router = Router::new().route("/health", get(|| async { "ok" })).merge(mcp);
    Ok(match sign_in {
        Some(sign_in) => router.merge(sign_in::routes(sign_in)),
        None => router,
    })
}

async fn stop_signal() {
    let interrupted = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        let Ok(mut terminated) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) else {
            let _ = interrupted.await;
            return;
        };
        tokio::select! {
            _ = interrupted => {}
            _ = terminated.recv() => {}
        }
    }
    #[cfg(not(unix))]
    let _ = interrupted.await;
}

pub async fn serve(server: TypserifServer, options: HttpOptions) -> anyhow::Result<()> {
    let stopping = CancellationToken::new();
    let listener = TcpListener::bind(&options.address).await?;
    tracing::info!("Listening on http://{}/mcp", listener.local_addr()?);
    let router = router(server, &options, stopping.clone())?;
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            stop_signal().await;
            stopping.cancel();
        })
        .await?;
    Ok(())
}
