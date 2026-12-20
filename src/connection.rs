use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::json;
use url::Url;

use crate::api::versioned;
use crate::problem::{said_in, Problem};

const TOO_OLD: &str = "This server does not support connecting apps. It needs a newer version of Typserif.";

#[derive(Deserialize)]
pub struct Connection {
    pub key: String,
    pub name: String,
    pub username: String,
    pub scopes: Vec<String>,
    pub expires_at: Option<String>,
}

pub fn connect_page(server: &Url) -> anyhow::Result<Url> {
    let mut page = server.clone();
    page.path_segments_mut().map_err(|()| anyhow::anyhow!("This address cannot be used"))?.pop_if_empty().push("connect");
    Ok(page)
}

pub async fn exchange(client: &Client, server: &Url, code: &str) -> Result<Connection, Problem> {
    let response = client.post(versioned(server, &["connect"])?).json(&json!({ "code": code })).send().await?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if status.is_success() {
        return serde_json::from_str(&body).map_err(|_| Problem::new(TOO_OLD));
    }
    let message = if matches!(status, StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED) { TOO_OLD.to_string() } else { said_in(&body) };
    Err(Problem { status: Some(status), message })
}
