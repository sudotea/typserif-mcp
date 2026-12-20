use std::collections::HashMap;
use std::sync::Arc;

use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::tool::ToolCallContext;
use rmcp::model::{CallToolRequestParams, CallToolResponse, ErrorData, Implementation, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, ServerHandler};
use serde_json::Value;

use crate::api::{Api, Credentials, Session};
use crate::problem::Problem;
use crate::scopes::{allows_any, Scope};

const INSTRUCTIONS: &str = include_str!("instructions.md");

struct Catalog {
    router: ToolRouter<TypserifServer>,
    scopes: HashMap<String, &'static [Scope]>,
}

#[derive(Clone)]
pub struct TypserifServer {
    api: Api,
    allowed: Vec<Scope>,
    credentials: Option<Credentials>,
    catalog: Arc<Catalog>,
}

impl Catalog {
    fn new(allowed: &[Scope]) -> Self {
        let mut catalog = Self { router: ToolRouter::new(), scopes: HashMap::new() };
        for (router, scopes) in TypserifServer::tool_groups() {
            if !scopes.is_empty() && !allows_any(allowed, scopes) {
                continue;
            }
            catalog.scopes.extend(router.list_all().into_iter().map(|tool| (tool.name.to_string(), scopes)));
            catalog.router.merge(router);
        }
        catalog
    }

    fn usable_tools(&self, usable: &[Scope]) -> Vec<Tool> {
        let mut tools = self.router.list_all();
        tools.retain(|tool| self.scopes.get(tool.name.as_ref()).is_some_and(|scopes| scopes.is_empty() || allows_any(usable, scopes)));
        tools
    }
}

impl TypserifServer {
    pub fn new(api: Api, allowed: Vec<Scope>, credentials: Option<Credentials>) -> Self {
        Self { catalog: Arc::new(Catalog::new(&allowed)), api, allowed, credentials }
    }

    pub fn api(&self) -> &Api {
        &self.api
    }

    pub fn session(&self, context: &RequestContext<RoleServer>) -> Result<Session, Problem> {
        let credentials = match &self.credentials {
            Some(credentials) => Some(credentials.clone()),
            None => context.extensions.get::<axum::http::request::Parts>().and_then(|parts| Credentials::from_headers(&parts.headers)),
        };
        credentials.map(|credentials| self.api.session(credentials)).ok_or_else(|| Problem::new("Send a Typserif API key as Authorization: Bearer <key>"))
    }

    async fn usable_scopes(&self, context: &RequestContext<RoleServer>) -> Result<Vec<Scope>, Problem> {
        let account = self.session(context)?.get(&["me"]).await?;
        let names = account["key"]["usable_scopes"].as_array().into_iter().flatten().filter_map(Value::as_str);
        Ok(names.filter_map(Scope::parse).filter(|scope| self.allowed.contains(scope)).collect())
    }
}

impl ServerHandler for TypserifServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("typserif-mcp", env!("CARGO_PKG_VERSION")).with_title("Typserif"))
            .with_instructions(INSTRUCTIONS)
    }

    async fn list_tools(&self, _request: Option<PaginatedRequestParams>, context: RequestContext<RoleServer>) -> Result<ListToolsResult, ErrorData> {
        let usable = self.usable_scopes(&context).await.map_err(|problem| ErrorData::internal_error(problem.message, None))?;
        Ok(ListToolsResult::with_all_items(self.catalog.usable_tools(&usable)))
    }

    async fn call_tool(&self, request: CallToolRequestParams, context: RequestContext<RoleServer>) -> Result<CallToolResponse, ErrorData> {
        tracing::info!(tool = %request.name, "Tool called");
        self.catalog.router.call(ToolCallContext::new(self, request, context)).await
    }

    fn get_tool(&self, name: &str) -> Option<Tool> {
        self.catalog.router.get(name).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(tools: Vec<Tool>) -> Vec<String> {
        tools.into_iter().map(|tool| tool.name.to_string()).collect()
    }

    #[test]
    fn keys_only_see_tools_they_can_use() {
        let catalog = Catalog::new(&Scope::ALL);
        let reading = names(catalog.usable_tools(&[Scope::Read]));
        assert!(reading.contains(&"read_text".to_string()) && reading.contains(&"list_comments".to_string()));
        assert!(!reading.contains(&"edit_text".to_string()) && !reading.contains(&"add_comment".to_string()));
        assert_eq!(names(catalog.usable_tools(&[])), ["whoami"]);
    }

    #[test]
    fn the_server_can_leave_out_tools() {
        let catalog = Catalog::new(&[Scope::Read]);
        assert!(catalog.router.has_route("read_text") && !catalog.router.has_route("edit_text") && !catalog.router.has_route("git_push"));
    }

    #[test]
    fn every_tool_says_what_it_does_and_whether_it_changes_anything() {
        for tool in Catalog::new(&Scope::ALL).router.list_all() {
            assert!(tool.description.as_ref().is_some_and(|text| text.len() > 20), "{}", tool.name);
            assert!(tool.annotations.as_ref().is_some_and(|notes| notes.read_only_hint.is_some()), "{}", tool.name);
        }
    }
}
