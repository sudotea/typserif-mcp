use rmcp::handler::server::wrapper::Parameters;
use rmcp::service::RequestContext;
use rmcp::{tool, tool_router, RoleServer};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

use super::reply::{only, Reply};
use super::target::{ItemTarget, TextTarget};
use super::Answer;
use crate::server::TypserifServer;

const COMMENT: &[&str] = &["id", "parent_id", "file_id", "content", "quoted_text", "resolved", "from", "to", "created_at", "via_key"];
const SUGGESTION: &[&str] =
    &["id", "file_id", "original_text", "replacement_text", "note", "status", "from", "to", "created_at", "via_key"];

#[derive(Deserialize, JsonSchema)]
pub struct ListReviews {
    #[serde(flatten)]
    target: ItemTarget,
    #[schemars(description = "Also return what is already resolved, accepted, rejected or withdrawn")]
    #[serde(default)]
    include_closed: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct AddComment {
    #[serde(flatten)]
    target: TextTarget,
    #[schemars(description = "What to say")]
    content: String,
    #[schemars(description = "Exact text the comment is about. Leave out to comment on the whole text.")]
    quote: Option<String>,
    #[schemars(description = "Which match to use when the quote appears more than once, counted from 1")]
    occurrence: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ReplyToComment {
    #[schemars(description = "Id of the comment")]
    comment_id: String,
    #[schemars(description = "What to say")]
    content: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct UpdateComment {
    #[schemars(description = "Id of the comment")]
    comment_id: String,
    #[schemars(description = "New text. Only for your own comments.")]
    content: Option<String>,
    #[schemars(description = "true to resolve the thread, false to open it again")]
    resolved: Option<bool>,
}

#[derive(Deserialize, JsonSchema)]
pub struct CommentId {
    #[schemars(description = "Id of the comment")]
    comment_id: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct SuggestChange {
    #[serde(flatten)]
    target: TextTarget,
    #[schemars(description = "Exact text to change")]
    old_text: String,
    #[schemars(description = "Text to put in its place")]
    new_text: String,
    #[schemars(description = "Which match to use when old_text appears more than once, counted from 1")]
    occurrence: Option<usize>,
    #[schemars(description = "Why the change is a good idea")]
    note: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Decision {
    Accept,
    Reject,
    Withdraw,
}

#[derive(Deserialize, JsonSchema)]
pub struct DecideSuggestion {
    #[schemars(description = "Id of the suggestion")]
    suggestion_id: String,
    #[schemars(description = "accept puts the change into the text and reject declines it, both need the edit scope. withdraw takes back your own suggestion.")]
    decision: Decision,
}

fn with_author(item: &Value, fields: &[&str]) -> Value {
    let mut shown = only(item, fields);
    if let Some(name) = item["author"]["name"].as_str() {
        shown["author"] = json!(name);
    }
    shown
}

fn with_authors(items: &Value, fields: &[&str]) -> Reply {
    Reply::Data(items.as_array().into_iter().flatten().map(|item| with_author(item, fields)).collect())
}

#[tool_router(router = review_reading_tools, vis = "pub")]
impl TypserifServer {
    #[tool(
        description = "List open comment threads of a document or project with their replies and what they quote.",
        annotations(title = "List comments", read_only_hint = true, open_world_hint = false)
    )]
    async fn list_comments(&self, Parameters(request): Parameters<ListReviews>, context: RequestContext<RoleServer>) -> Answer {
        let status = if request.include_closed { "" } else { "open" };
        let found = self.session(&context)?.get_with(&request.target.item()?.path(&["comments"]), &[("status", status)]).await?;
        Ok(with_authors(&found, COMMENT))
    }

    #[tool(
        description = "List suggested changes of a document or project that are waiting for a decision.",
        annotations(title = "List suggestions", read_only_hint = true, open_world_hint = false)
    )]
    async fn list_suggestions(&self, Parameters(request): Parameters<ListReviews>, context: RequestContext<RoleServer>) -> Answer {
        let status = if request.include_closed { "" } else { "pending" };
        let found = self.session(&context)?.get_with(&request.target.item()?.path(&["suggestions"]), &[("status", status)]).await?;
        Ok(with_authors(&found, SUGGESTION))
    }
}

#[tool_router(router = reviewing_tools, vis = "pub")]
impl TypserifServer {
    #[tool(
        description = "Comment on a document or project file, on quoted text or on the whole text. People who can open it see the comment.",
        annotations(title = "Add comment", read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn add_comment(&self, Parameters(request): Parameters<AddComment>, context: RequestContext<RoleServer>) -> Answer {
        let session = self.session(&context)?;
        let text = request.target.text(&session).await?;
        let body = json!({ "content": request.content, "quote": request.quote, "occurrence": request.occurrence });
        let created = session.post(&text.path(&["comments"]), &body).await?;
        Ok(Reply::Data(only(&created, &["id", "quoted_text"])))
    }

    #[tool(
        description = "Reply in a comment thread. This opens a resolved thread again.",
        annotations(title = "Reply to comment", read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn reply_to_comment(&self, Parameters(request): Parameters<ReplyToComment>, context: RequestContext<RoleServer>) -> Answer {
        let created = self.session(&context)?.post(&["comments", &request.comment_id, "replies"], &json!({ "content": request.content })).await?;
        Ok(Reply::Data(only(&created, &["id", "parent_id"])))
    }

    #[tool(
        description = "Resolve or reopen a comment thread, or change the text of your own comment.",
        annotations(title = "Update comment", read_only_hint = false, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn update_comment(&self, Parameters(request): Parameters<UpdateComment>, context: RequestContext<RoleServer>) -> Answer {
        let body = json!({ "content": request.content, "resolved": request.resolved });
        let changed = self.session(&context)?.patch(&["comments", &request.comment_id], &body).await?;
        Ok(Reply::Data(only(&changed, &["id", "content", "resolved"])))
    }

    #[tool(
        description = "Delete your own comment. If it starts a thread, the replies are deleted too.",
        annotations(title = "Delete comment", read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn delete_comment(&self, Parameters(request): Parameters<CommentId>, context: RequestContext<RoleServer>) -> Answer {
        self.session(&context)?.delete(&["comments", &request.comment_id]).await?;
        Ok(Reply::Data(json!({ "deleted": request.comment_id })))
    }

    #[tool(
        description = "Suggest a change to a document or project file without making it. People can accept or reject it.",
        annotations(title = "Suggest change", read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn suggest_change(&self, Parameters(request): Parameters<SuggestChange>, context: RequestContext<RoleServer>) -> Answer {
        let session = self.session(&context)?;
        let text = request.target.text(&session).await?;
        let body = json!({ "quote": request.old_text, "occurrence": request.occurrence, "replacement": request.new_text, "note": request.note });
        let created = session.post(&text.path(&["suggestions"]), &body).await?;
        Ok(Reply::Data(only(&created, &["id", "status"])))
    }
}

#[tool_router(router = deciding_tools, vis = "pub")]
impl TypserifServer {
    #[tool(
        description = "Accept or reject a suggested change, or withdraw your own. Accepting changes the text.",
        annotations(title = "Decide on suggestion", read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn decide_suggestion(&self, Parameters(request): Parameters<DecideSuggestion>, context: RequestContext<RoleServer>) -> Answer {
        let status = match request.decision {
            Decision::Accept => "accepted",
            Decision::Reject => "rejected",
            Decision::Withdraw => "withdrawn",
        };
        let changed = self.session(&context)?.patch(&["suggestions", &request.suggestion_id], &json!({ "status": status })).await?;
        Ok(Reply::Data(only(&changed, &["id", "status"])))
    }
}
