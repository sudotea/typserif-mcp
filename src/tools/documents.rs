use reqwest::Method;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::service::RequestContext;
use rmcp::{tool, tool_router, RoleServer};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

use super::rendering::Language;
use super::reply::{only, Reply};
use super::target::{Loaded, Text, TextTarget};
use super::Answer;
use crate::api::Session;
use crate::problem::Problem;
use crate::server::TypserifServer;
use crate::text;

const MAX_ATTEMPTS: usize = 3;

#[derive(Deserialize, JsonSchema)]
pub struct CreateDocument {
    title: String,
    #[schemars(description = "The whole text. Leave out to start with an example.")]
    content: Option<String>,
    #[serde(default)]
    language: Language,
    #[schemars(description = "Folder to put it in")]
    folder_id: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct QuotedEdit {
    #[schemars(description = "Exact text to replace, with enough around it to appear only once")]
    old_text: String,
    #[schemars(description = "Text to put in its place. Empty to delete.")]
    new_text: String,
    #[schemars(description = "Which match to use when old_text appears more than once, counted from 1")]
    occurrence: Option<usize>,
}

fn check_by_default() -> bool {
    true
}

#[derive(Deserialize, JsonSchema)]
pub struct EditText {
    #[serde(flatten)]
    target: TextTarget,
    #[schemars(description = "Changes to make together. All quotes refer to the text as it is now, and edits cannot overlap.")]
    edits: Vec<QuotedEdit>,
    #[schemars(description = "Compile afterwards and report errors. On unless set to false.")]
    #[serde(default = "check_by_default")]
    check: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct ReplaceText {
    #[serde(flatten)]
    target: TextTarget,
    #[schemars(description = "The whole new text")]
    content: String,
    #[schemars(description = "Hash from read_text, so changes made by others since then are not lost")]
    base_hash: String,
    #[schemars(description = "Compile afterwards and report errors. On unless set to false.")]
    #[serde(default = "check_by_default")]
    check: bool,
}

impl Language {
    pub fn name(self) -> &'static str {
        match self {
            Self::Typst => "typst",
            Self::Latex => "latex",
        }
    }
}

fn edits_in_bytes(content: &str, edits: &[QuotedEdit]) -> Result<Value, Problem> {
    let found = edits.iter().map(|edit| {
        let range = text::find(content, &edit.old_text, edit.occurrence)?;
        Ok(json!({ "from": range.start, "to": range.end, "expected": edit.old_text, "insert": edit.new_text }))
    });
    Ok(json!({ "offsets": "utf8", "edits": found.collect::<Result<Vec<_>, Problem>>()? }))
}

async fn apply_edits(session: &Session, text: &Text, edits: &[QuotedEdit]) -> Result<Value, Problem> {
    let mut attempt = 1;
    loop {
        let Loaded { content, .. } = text.load(session).await?;
        match session.patch(&text.path(&["text"]), &edits_in_bytes(&content, edits)?).await {
            Err(problem) if problem.is_conflict() && attempt < MAX_ATTEMPTS => attempt += 1,
            answer => return answer,
        }
    }
}

async fn saved(session: &Session, text: &Text, answer: &Value, check: bool) -> Reply {
    let mut reply = json!({ "saved": true, "hash": answer["hash"] });
    if check {
        reply["check"] = match text.check(session).await {
            Ok(report) => report,
            Err(problem) => json!({ "not_checked": problem.message }),
        };
    }
    Reply::Data(reply)
}

#[tool_router(router = document_tools, vis = "pub")]
impl TypserifServer {
    #[tool(
        description = "Create a document with one Typst or LaTeX text. Use create_project for work with several files.",
        annotations(title = "Create document", read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn create_document(&self, Parameters(request): Parameters<CreateDocument>, context: RequestContext<RoleServer>) -> Answer {
        let body = json!({ "title": request.title, "content": request.content, "language": request.language.name(), "folder_id": request.folder_id });
        let created = self.session(&context)?.post(&["documents"], &body).await?;
        Ok(Reply::Data(only(&created, &["id", "title", "folder_id", "hash"])))
    }

    #[tool(
        description = "Change parts of a document or project text file by quoting the text to replace. Saved at once and shown to people who have it open. Reports compile errors.",
        annotations(title = "Edit text", read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn edit_text(&self, Parameters(request): Parameters<EditText>, context: RequestContext<RoleServer>) -> Answer {
        let session = self.session(&context)?;
        let text = request.target.text(&session).await?;
        let answer = apply_edits(&session, &text, &request.edits).await?;
        Ok(saved(&session, &text, &answer, request.check).await)
    }

    #[tool(
        description = "Replace the whole text of a document or project text file. Use edit_text for smaller changes. Reports compile errors.",
        annotations(title = "Replace text", read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn replace_text(&self, Parameters(request): Parameters<ReplaceText>, context: RequestContext<RoleServer>) -> Answer {
        let session = self.session(&context)?;
        let text = request.target.text(&session).await?;
        let body = json!({ "content": request.content, "base_hash": request.base_hash });
        let answer = session.change(Method::PUT, &text.path(&["text"]), &body).await?;
        Ok(saved(&session, &text, &answer, request.check).await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_become_byte_ranges() {
        let edits = [QuotedEdit { old_text: "two".to_string(), new_text: "2".to_string(), occurrence: None }];
        let body = edits_in_bytes("h\u{e9} two", &edits).unwrap();
        assert_eq!(body["edits"][0], json!({ "from": 4, "to": 7, "expected": "two", "insert": "2" }));
        assert!(edits_in_bytes("one", &edits).is_err());
    }
}
