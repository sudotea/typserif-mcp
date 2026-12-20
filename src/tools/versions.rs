use rmcp::handler::server::wrapper::Parameters;
use rmcp::service::RequestContext;
use rmcp::{tool, tool_router, RoleServer};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

use super::reply::{only, rows, Reply};
use super::target::ItemTarget;
use super::Answer;
use crate::server::TypserifServer;
use crate::text;

const VERSION: &[&str] = &["id", "kind", "label", "created_at", "via_key"];
const DEFAULT_LIMIT: usize = 20;

#[derive(Deserialize, JsonSchema)]
pub struct ListVersions {
    #[serde(flatten)]
    target: ItemTarget,
    #[schemars(description = "How many versions to return, 20 unless set")]
    limit: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ReadVersion {
    document_id: String,
    version_id: String,
    #[schemars(description = "First line to read, counted from 1")]
    from_line: Option<usize>,
    #[schemars(description = "Last line to read. 400 lines are read unless set.")]
    to_line: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SaveVersion {
    #[serde(flatten)]
    target: ItemTarget,
    #[schemars(description = "Short name for the version")]
    label: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct RestoreVersion {
    #[serde(flatten)]
    target: ItemTarget,
    version_id: String,
}

#[tool_router(router = version_reading_tools, vis = "pub")]
impl TypserifServer {
    #[tool(
        description = "List saved versions of a document or project, newest first.",
        annotations(title = "List versions", read_only_hint = true, open_world_hint = false)
    )]
    async fn list_versions(&self, Parameters(request): Parameters<ListVersions>, context: RequestContext<RoleServer>) -> Answer {
        let found = self.session(&context)?.get(&request.target.item()?.path(&["versions"])).await?;
        let mut versions = rows(&found, VERSION);
        let total = versions.len();
        versions.truncate(request.limit.unwrap_or(DEFAULT_LIMIT));
        Ok(Reply::Data(json!({ "total": total, "versions": versions })))
    }

    #[tool(
        description = "Read the text of a saved version of a document.",
        annotations(title = "Read version", read_only_hint = true, open_world_hint = false)
    )]
    async fn read_version(&self, Parameters(request): Parameters<ReadVersion>, context: RequestContext<RoleServer>) -> Answer {
        let version = self.session(&context)?.get(&["documents", &request.document_id, "versions", &request.version_id]).await?;
        let part = text::part(version["content"].as_str().unwrap_or_default(), request.from_line, request.to_line);
        let mut about = only(&version, VERSION);
        about["lines"] = Value::String(format!("{}-{}", part.first_line, part.last_line));
        about["total_lines"] = json!(part.total_lines);
        Ok(Reply::Text { about, content: part.content })
    }
}

#[tool_router(router = version_tools, vis = "pub")]
impl TypserifServer {
    #[tool(
        description = "Save the current state of a document or project as a version, for example before larger changes.",
        annotations(title = "Save version", read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn save_version(&self, Parameters(request): Parameters<SaveVersion>, context: RequestContext<RoleServer>) -> Answer {
        let session = self.session(&context)?;
        let saved = session.post(&request.target.item()?.path(&["versions"]), &json!({ "label": request.label })).await?;
        Ok(Reply::Data(json!({ "created": saved["created"], "version": only(&saved["version"], VERSION) })))
    }

    #[tool(
        description = "Go back to a saved version of a document or project. The current state is saved as a version first.",
        annotations(title = "Restore version", read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn restore_version(&self, Parameters(request): Parameters<RestoreVersion>, context: RequestContext<RoleServer>) -> Answer {
        let session = self.session(&context)?;
        session.post(&request.target.item()?.path(&["versions", &request.version_id, "restore"]), &json!({})).await?;
        Ok(Reply::Data(json!({ "restored": request.version_id })))
    }
}
