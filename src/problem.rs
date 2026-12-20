use reqwest::StatusCode;
use rmcp::model::{ContentBlock, IntoContents};
use serde_json::Value;

const LONGEST_MESSAGE: usize = 2000;

#[derive(Debug)]
pub struct Problem {
    pub status: Option<StatusCode>,
    pub message: String,
}

pub fn said_in(body: &str) -> String {
    let found = match serde_json::from_str::<Value>(body) {
        Ok(Value::Object(fields)) => fields.get("error").and_then(Value::as_str).unwrap_or(body).to_string(),
        _ => body.trim().to_string(),
    };
    found.chars().take(LONGEST_MESSAGE).collect()
}

impl Problem {
    pub fn new(message: impl Into<String>) -> Self {
        Self { status: None, message: message.into() }
    }

    pub fn is_conflict(&self) -> bool {
        self.status == Some(StatusCode::CONFLICT)
    }

    pub fn from_answer(status: StatusCode, body: &str) -> Self {
        let said = said_in(body);
        let hint = match status {
            StatusCode::UNAUTHORIZED => "Check the Typserif API key.",
            StatusCode::NOT_FOUND => "It may not exist, or this key may not reach it.",
            StatusCode::TOO_MANY_REQUESTS => "Wait a minute before trying again.",
            _ => "",
        };
        let said = said.trim_end_matches('.');
        let message = format!("Typserif answered {}: {said}. {hint}", status.as_u16());
        Self { status: Some(status), message: message.trim_end().to_string() }
    }
}

impl From<reqwest::Error> for Problem {
    fn from(error: reqwest::Error) -> Self {
        let reason = if error.is_timeout() {
            "Typserif took too long to answer"
        } else if error.is_connect() {
            "Typserif could not be reached"
        } else {
            "The answer from Typserif could not be read"
        };
        tracing::warn!("{reason}: {}", error.without_url());
        Self::new(reason)
    }
}

impl IntoContents for Problem {
    fn into_contents(self) -> Vec<ContentBlock> {
        vec![ContentBlock::text(self.message)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_come_from_either_kind_of_answer() {
        let plain = Problem::from_answer(StatusCode::NOT_FOUND, "Document not found");
        assert_eq!(plain.message, "Typserif answered 404: Document not found. It may not exist, or this key may not reach it.");
        let json = Problem::from_answer(StatusCode::CONFLICT, r#"{"error":"The text has changed","hash":"abc"}"#);
        assert!(json.is_conflict() && json.message.ends_with("The text has changed."));
    }
}
