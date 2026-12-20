use rmcp::handler::server::wrapper::Parameters;
use rmcp::service::RequestContext;
use rmcp::{tool, tool_router, RoleServer};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

use super::reply::Reply;
use super::target::ItemTarget;
use super::Answer;
use crate::server::TypserifServer;

const DEFAULT_SCALE: f32 = 0.75;

#[derive(Deserialize, JsonSchema, Clone, Copy, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Typst,
    Latex,
}

#[derive(Deserialize, JsonSchema)]
pub struct PageChoice {
    #[schemars(description = "Page to show, counted from 1")]
    page: Option<usize>,
    #[schemars(description = "Size of the image from 0.25 to 4, 0.75 unless set. Use more to read small text.")]
    scale: Option<f32>,
}

#[derive(Deserialize, JsonSchema)]
pub struct RenderPage {
    #[serde(flatten)]
    target: ItemTarget,
    #[serde(flatten)]
    choice: PageChoice,
}

#[derive(Deserialize, JsonSchema)]
pub struct RenderCode {
    #[schemars(description = "Complete Typst or LaTeX source")]
    code: String,
    #[serde(default)]
    language: Language,
    #[serde(flatten)]
    choice: PageChoice,
}

impl PageChoice {
    fn request(&self) -> Value {
        json!({ "format": "png", "page": self.page.unwrap_or(1), "scale": self.scale.unwrap_or(DEFAULT_SCALE) })
    }
}

#[tool_router(router = rendering_tools, vis = "pub")]
impl TypserifServer {
    #[tool(
        description = "Show one page of a document or project as an image, to check how it looks.",
        annotations(title = "Show a page", read_only_hint = true, open_world_hint = false)
    )]
    async fn render_page(&self, Parameters(request): Parameters<RenderPage>, context: RequestContext<RoleServer>) -> Answer {
        let session = self.session(&context)?;
        Ok(Reply::Picture(session.render(&request.target.item()?.path(&["render"]), &request.choice.request()).await?))
    }

    #[tool(
        description = "Compile Typst or LaTeX source that is not stored in Typserif and show one page as an image.",
        annotations(title = "Render code", read_only_hint = true, open_world_hint = false)
    )]
    async fn render_code(&self, Parameters(request): Parameters<RenderCode>, context: RequestContext<RoleServer>) -> Answer {
        let language = match request.language {
            Language::Typst => "typst",
            Language::Latex => "latex",
        };
        let mut body = request.choice.request();
        body["code"] = Value::String(request.code);
        Ok(Reply::Picture(self.session(&context)?.render(&[language, "render"], &body).await?))
    }
}
