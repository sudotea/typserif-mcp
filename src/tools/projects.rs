use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use reqwest::multipart::{Form, Part};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::service::RequestContext;
use rmcp::{tool, tool_router, RoleServer};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

use super::rendering::Language;
use super::reply::{only, rows, Reply};
use super::target::file_id;
use super::Answer;
use crate::problem::Problem;
use crate::server::TypserifServer;

#[derive(Deserialize, JsonSchema)]
pub struct CreateProject {
    name: String,
    #[serde(default)]
    language: Language,
    #[schemars(description = "Folder to put it in")]
    folder_id: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct CreateFromTemplate {
    #[schemars(description = "Name of the template on Typst Universe, such as charged-ieee")]
    template: String,
    #[schemars(description = "Version of the template, such as 0.1.4")]
    version: String,
    #[schemars(description = "Namespace of the template, 'preview' unless set")]
    namespace: Option<String>,
    #[schemars(description = "Name of the new document or project")]
    title: String,
    #[schemars(description = "Folder to put it in")]
    folder_id: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct CreateFile {
    project_id: String,
    #[schemars(description = "Path of the new file, such as chapters/intro.typ")]
    path: String,
    #[schemars(description = "The whole text")]
    #[serde(default)]
    content: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct UploadFile {
    #[schemars(description = "Project to put the file in. Leave out to upload to the drive.")]
    project_id: Option<String>,
    #[schemars(description = "Path in the project, such as figures/plot.png, or the file name for the drive")]
    path: String,
    #[schemars(description = "The file's bytes as base64")]
    data: String,
    #[schemars(description = "Replace a project file that already has this path. A project version is saved first.")]
    #[serde(default)]
    replace: bool,
    #[schemars(description = "Drive folder, only without project_id")]
    folder_id: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct MoveFile {
    project_id: String,
    #[schemars(description = "Current path")]
    file: String,
    #[schemars(description = "New path")]
    new_path: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct ProjectFile {
    project_id: String,
    #[schemars(description = "Path of the file")]
    file: String,
}

fn file_part(name: &str, data: &str) -> Result<Part, Problem> {
    let bytes = BASE64.decode(data.trim()).map_err(|_| Problem::new("data is not valid base64"))?;
    Ok(Part::bytes(bytes).file_name(name.to_string()).mime_str(mime_type(name))?)
}

fn mime_type(name: &str) -> &'static str {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "csv" => "text/csv",
        "typ" | "tex" | "bib" | "txt" | "md" | "json" | "toml" | "yaml" | "yml" => "text/plain",
        _ => "application/octet-stream",
    }
}

#[tool_router(router = project_tools, vis = "pub")]
impl TypserifServer {
    #[tool(
        description = "Create a Typst or LaTeX project with a main file.",
        annotations(title = "Create project", read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn create_project(&self, Parameters(request): Parameters<CreateProject>, context: RequestContext<RoleServer>) -> Answer {
        let body = json!({ "name": request.name, "language": request.language.name(), "folder_id": request.folder_id });
        let created = self.session(&context)?.post(&["projects"], &body).await?;
        let mut answer = only(&created, &["id", "name", "entrypoint"]);
        answer["files"] = Value::Array(rows(&created["files"], &["path", "kind"]));
        Ok(Reply::Data(answer))
    }

    #[tool(
        description = "Create a document or project from a Typst Universe template.",
        annotations(title = "Use template", read_only_hint = false, destructive_hint = false, open_world_hint = true)
    )]
    async fn create_from_template(&self, Parameters(request): Parameters<CreateFromTemplate>, context: RequestContext<RoleServer>) -> Answer {
        let body = json!({
            "name": request.template,
            "version": request.version,
            "namespace": request.namespace,
            "title": request.title,
            "folder_id": request.folder_id,
        });
        Ok(Reply::Data(self.session(&context)?.post(&["templates", "create"], &body).await?))
    }

    #[tool(
        description = "Create a text file in a project. Fails if the path is taken.",
        annotations(title = "Create project file", read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn create_project_file(&self, Parameters(request): Parameters<CreateFile>, context: RequestContext<RoleServer>) -> Answer {
        let body = json!({ "path": request.path, "content": request.content });
        Ok(Reply::Data(self.session(&context)?.post(&["projects", &request.project_id, "files"], &body).await?))
    }

    #[tool(
        description = "Upload an image, data file or other small file to a project or to the drive.",
        annotations(title = "Upload file", read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn upload_file(&self, Parameters(request): Parameters<UploadFile>, context: RequestContext<RoleServer>) -> Answer {
        let session = self.session(&context)?;
        let (folder, name) = request.path.rsplit_once('/').unwrap_or(("", &request.path));
        let part = file_part(name, &request.data)?;
        let Some(project_id) = &request.project_id else {
            let folder_id = request.folder_id.as_deref().unwrap_or_default();
            return Ok(Reply::Data(session.upload(&["files"], &[("folder_id", folder_id)], Form::new().part("file", part)).await?));
        };
        let form = Form::new().text("folder", folder.to_string()).part("file", part);
        let replace = if request.replace { "true" } else { "false" };
        let stored = session.upload(&["projects", project_id, "files", "upload"], &[("replace", replace)], form).await?;
        Ok(Reply::Data(Value::Array(rows(&stored, &["path", "kind"]))))
    }

    #[tool(
        description = "Rename or move a project file. Imports that use the old path are not changed.",
        annotations(title = "Move project file", read_only_hint = false, destructive_hint = false, open_world_hint = false)
    )]
    async fn move_project_file(&self, Parameters(request): Parameters<MoveFile>, context: RequestContext<RoleServer>) -> Answer {
        let session = self.session(&context)?;
        let file_id = file_id(&session, &request.project_id, &request.file).await?;
        let body = json!({ "path": request.new_path });
        Ok(Reply::Data(session.patch(&["projects", &request.project_id, "files", &file_id], &body).await?))
    }

    #[tool(
        description = "Delete a project file. A version of the project is saved first, so restore_version can bring it back.",
        annotations(title = "Delete project file", read_only_hint = false, destructive_hint = true, open_world_hint = false)
    )]
    async fn delete_project_file(&self, Parameters(request): Parameters<ProjectFile>, context: RequestContext<RoleServer>) -> Answer {
        let session = self.session(&context)?;
        let file_id = file_id(&session, &request.project_id, &request.file).await?;
        Ok(Reply::Data(session.delete(&["projects", &request.project_id, "files", &file_id]).await?))
    }

    #[tool(
        description = "Choose the main file of a project, the one that is compiled.",
        annotations(title = "Set main file", read_only_hint = false, destructive_hint = false, idempotent_hint = true, open_world_hint = false)
    )]
    async fn set_main_file(&self, Parameters(request): Parameters<ProjectFile>, context: RequestContext<RoleServer>) -> Answer {
        let body = json!({ "entrypoint": request.file });
        Ok(Reply::Data(self.session(&context)?.patch(&["projects", &request.project_id], &body).await?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uploads_keep_their_file_type() {
        assert_eq!((mime_type("plot.PNG"), mime_type("data.csv"), mime_type("unknown")), ("image/png", "text/csv", "application/octet-stream"));
        assert!(file_part("plot.png", "YSxi").is_ok() && file_part("plot.png", "not base64!").is_err());
    }
}
