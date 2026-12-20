use rmcp::handler::server::wrapper::Parameters;
use rmcp::service::RequestContext;
use rmcp::{tool, tool_router, RoleServer};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

use super::reply::{only, Reply};
use super::Answer;
use crate::server::TypserifServer;

#[derive(Deserialize, JsonSchema)]
pub struct ImportRepository {
    #[schemars(description = "Name of the new project")]
    name: String,
    #[schemars(description = "Address of the repository")]
    repo_url: String,
    branch: String,
    #[schemars(description = "Use only this folder of the repository")]
    folder: Option<String>,
    #[schemars(description = "Typserif folder to put the project in")]
    folder_id: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct LinkedProject {
    project_id: String,
}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Resolution {
    Ask,
    KeepRepository,
    KeepMine,
}

#[derive(Deserialize, JsonSchema)]
pub struct Pull {
    project_id: String,
    #[schemars(description = "What to do with files changed on both sides. 'ask' changes nothing and lists them, and is used unless set.")]
    resolution: Option<Resolution>,
}

#[derive(Deserialize, JsonSchema)]
pub struct Push {
    project_id: String,
    #[schemars(description = "Commit message")]
    message: String,
    #[schemars(description = "Only these files. Every change is pushed unless set.")]
    paths: Option<Vec<String>>,
}

impl Resolution {
    fn name(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::KeepRepository => "keep_repository",
            Self::KeepMine => "keep_mine",
        }
    }
}

fn without_link(answer: &Value, fields: &[&str]) -> Value {
    let mut shown = only(answer, fields);
    shown["repository"] = only(&answer["link"], &["repo_url", "branch", "folder"]);
    shown
}

#[tool_router(router = git_tools, vis = "pub")]
impl TypserifServer {
    #[tool(
        description = "Create a project from a Git repository and keep them linked. Uses the Git account connected in Typserif.",
        annotations(title = "Import repository", read_only_hint = false, destructive_hint = false, open_world_hint = true)
    )]
    async fn git_import(&self, Parameters(request): Parameters<ImportRepository>, context: RequestContext<RoleServer>) -> Answer {
        let body = json!({
            "name": request.name,
            "repo_url": request.repo_url,
            "branch": request.branch,
            "folder": request.folder,
            "folder_id": request.folder_id,
        });
        let created = self.session(&context)?.post(&["git", "import"], &body).await?;
        Ok(Reply::Data(only(&created, &["id", "name", "entrypoint"])))
    }

    #[tool(
        description = "Show what changed in a linked project and in its repository since the last sync.",
        annotations(title = "Git changes", read_only_hint = true, open_world_hint = true)
    )]
    async fn git_changes(&self, Parameters(request): Parameters<LinkedProject>, context: RequestContext<RoleServer>) -> Answer {
        let found = self.session(&context)?.get(&["projects", &request.project_id, "git", "changes"]).await?;
        Ok(Reply::Data(without_link(&found, &["behind", "local", "remote", "conflicts"])))
    }

    #[tool(
        description = "Bring new commits from the repository into a linked project. A version of the project is saved first.",
        annotations(title = "Git pull", read_only_hint = false, destructive_hint = true, open_world_hint = true)
    )]
    async fn git_pull(&self, Parameters(request): Parameters<Pull>, context: RequestContext<RoleServer>) -> Answer {
        let body = json!({ "resolution": request.resolution.unwrap_or(Resolution::Ask).name() });
        let pulled = self.session(&context)?.post(&["projects", &request.project_id, "git", "pull"], &body).await?;
        Ok(Reply::Data(without_link(&pulled, &["applied", "updated", "removed", "conflicts", "too_large"])))
    }

    #[tool(
        description = "Commit the changes of a linked project and push them to its repository.",
        annotations(title = "Git push", read_only_hint = false, destructive_hint = true, open_world_hint = true)
    )]
    async fn git_push(&self, Parameters(request): Parameters<Push>, context: RequestContext<RoleServer>) -> Answer {
        let mut body = json!({ "message": request.message });
        if let Some(paths) = request.paths {
            body["paths"] = json!(paths);
        }
        let pushed = self.session(&context)?.post(&["projects", &request.project_id, "git", "push"], &body).await?;
        Ok(Reply::Data(without_link(&pushed, &["commit", "pushed"])))
    }
}
