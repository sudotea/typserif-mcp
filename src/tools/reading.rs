use rmcp::handler::server::wrapper::Parameters;
use rmcp::service::RequestContext;
use rmcp::{tool, tool_router, RoleServer};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

use super::reply::{only, rows, Reply};
use super::target::{ItemTarget, TextTarget};
use super::Answer;
use crate::server::TypserifServer;
use crate::text;

const DEFAULT_LIMIT: usize = 50;

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    Documents,
    Projects,
    Folders,
    Files,
    Shared,
    Starred,
    Teams,
}

#[derive(Deserialize, JsonSchema)]
pub struct ListItems {
    #[schemars(description = "What to list. 'files' are uploads in the drive, 'shared' are items other people shared.")]
    kind: ItemKind,
    #[schemars(description = "Only items in this folder")]
    folder_id: Option<String>,
    #[schemars(description = "Only items whose name contains this text")]
    name: Option<String>,
    #[schemars(description = "How many items to return, 50 unless set")]
    limit: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Search {
    #[schemars(description = "Words to look for, at least 2 characters")]
    query: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct ReadText {
    #[serde(flatten)]
    target: TextTarget,
    #[schemars(description = "First line to read, counted from 1")]
    from_line: Option<usize>,
    #[schemars(description = "Last line to read. 400 lines are read unless set.")]
    to_line: Option<usize>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ProjectId {
    #[schemars(description = "Id of the project")]
    project_id: String,
}

fn item_name(item: &Value) -> &str {
    item["title"].as_str().or_else(|| item["name"].as_str()).unwrap_or_default()
}

fn filtered(mut items: Vec<Value>, filter: &ListItems) -> Value {
    if let Some(folder_id) = &filter.folder_id {
        let field = if matches!(filter.kind, ItemKind::Folders) { "parent_id" } else { "folder_id" };
        items.retain(|item| item[field] == folder_id.as_str());
    }
    if let Some(name) = &filter.name {
        let wanted = name.to_lowercase();
        items.retain(|item| item_name(item).to_lowercase().contains(&wanted));
    }
    let total = items.len();
    items.truncate(filter.limit.unwrap_or(DEFAULT_LIMIT));
    json!({ "total": total, "items": items })
}

#[tool_router(router = account_tools, vis = "pub")]
impl TypserifServer {
    #[tool(
        description = "Show the account, the space and the API key in use: its scopes and the items it is limited to.",
        annotations(title = "Who am I", read_only_hint = true, open_world_hint = false)
    )]
    async fn whoami(&self, context: RequestContext<RoleServer>) -> Answer {
        let account = self.session(&context)?.get(&["me"]).await?;
        let key = only(&account["key"], &["name", "usable_scopes", "expires_at", "include_shared", "items"]);
        Ok(Reply::Data(json!({ "username": account["username"], "space": account["space"], "key": key })))
    }
}

#[tool_router(router = reading_tools, vis = "pub")]
impl TypserifServer {
    #[tool(
        description = "List documents, projects, folders, uploaded files, shared items, starred items or teams, with their ids.",
        annotations(title = "List items", read_only_hint = true, open_world_hint = false)
    )]
    async fn list_items(&self, Parameters(filter): Parameters<ListItems>, context: RequestContext<RoleServer>) -> Answer {
        const DOCUMENT: &[&str] = &["id", "title", "folder_id", "updated_at", "role"];
        const PROJECT: &[&str] = &["id", "name", "entrypoint", "folder_id", "updated_at", "role"];
        let session = self.session(&context)?;
        let (path, fields): (&str, &[&str]) = match filter.kind {
            ItemKind::Documents => ("documents", DOCUMENT),
            ItemKind::Projects => ("projects", PROJECT),
            ItemKind::Folders => ("folders", &["id", "name", "parent_id"]),
            ItemKind::Files => ("files", &["id", "name", "mime_type", "folder_id", "size_bytes"]),
            ItemKind::Teams => ("teams", &["id", "name", "role"]),
            ItemKind::Shared | ItemKind::Starred => {
                let found = session.get(&[if matches!(filter.kind, ItemKind::Shared) { "shared" } else { "starred" }]).await?;
                return Ok(Reply::Data(json!({
                    "documents": filtered(rows(&found["documents"], DOCUMENT), &filter),
                    "projects": filtered(rows(&found["projects"], PROJECT), &filter),
                })));
            }
        };
        Ok(Reply::Data(filtered(rows(&session.get(&[path]).await?, fields), &filter)))
    }

    #[tool(
        description = "Find documents, projects and project files by words in their name or text. Returns ids and short excerpts.",
        annotations(title = "Search", read_only_hint = true, open_world_hint = false)
    )]
    async fn search(&self, Parameters(search): Parameters<Search>, context: RequestContext<RoleServer>) -> Answer {
        let found = self.session(&context)?.get_with(&["search"], &[("q", &search.query)]).await?;
        Ok(Reply::Data(Value::Array(rows(&found, &["kind", "id", "project_id", "title", "match_count", "snippet"]))))
    }

    #[tool(
        description = "Read a document or a project text file. Returns its hash and line count, then the text. Long texts come in parts: continue with from_line.",
        annotations(title = "Read text", read_only_hint = true, open_world_hint = false)
    )]
    async fn read_text(&self, Parameters(request): Parameters<ReadText>, context: RequestContext<RoleServer>) -> Answer {
        let session = self.session(&context)?;
        let loaded = request.target.text(&session).await?.load(&session).await?;
        let part = text::part(&loaded.content, request.from_line, request.to_line);
        let about = json!({ "hash": loaded.hash, "lines": format!("{}-{}", part.first_line, part.last_line), "total_lines": part.total_lines });
        Ok(Reply::Text { about, content: part.content })
    }

    #[tool(
        description = "Show a project with its main file and the paths of all its files.",
        annotations(title = "Show project", read_only_hint = true, open_world_hint = false)
    )]
    async fn get_project(&self, Parameters(request): Parameters<ProjectId>, context: RequestContext<RoleServer>) -> Answer {
        let project = self.session(&context)?.get(&["projects", &request.project_id]).await?;
        let mut answer = only(&project, &["id", "name", "entrypoint", "folder_id", "updated_at", "role"]);
        answer["files"] = Value::Array(rows(&project["files"], &["path", "kind"]));
        Ok(Reply::Data(answer))
    }
}

#[tool_router(router = checking_tools, vis = "pub")]
impl TypserifServer {
    #[tool(
        description = "Compile a document or project and report whether it works, with each error's file and line.",
        annotations(title = "Check for errors", read_only_hint = true, open_world_hint = false)
    )]
    async fn check(&self, Parameters(target): Parameters<ItemTarget>, context: RequestContext<RoleServer>) -> Answer {
        let session = self.session(&context)?;
        Ok(Reply::Data(session.post(&target.item()?.path(&["check"]), &json!({})).await?))
    }
}
