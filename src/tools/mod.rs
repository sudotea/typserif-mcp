mod documents;
mod git;
mod projects;
mod reading;
mod rendering;
mod reply;
mod review;
mod target;
mod versions;

use rmcp::handler::server::router::tool::ToolRouter;

use crate::problem::Problem;
use crate::scopes::Scope;
use crate::server::TypserifServer;
use reply::Reply;

type Answer = Result<Reply, Problem>;

impl TypserifServer {
    pub fn tool_groups() -> Vec<(ToolRouter<Self>, &'static [Scope])> {
        vec![
            (Self::account_tools(), &[]),
            (Self::reading_tools(), &[Scope::Read]),
            (Self::version_reading_tools(), &[Scope::Read]),
            (Self::checking_tools(), &[Scope::Read, Scope::Render]),
            (Self::rendering_tools(), &[Scope::Render]),
            (Self::review_reading_tools(), &[Scope::Read, Scope::Review]),
            (Self::reviewing_tools(), &[Scope::Review]),
            (Self::deciding_tools(), &[Scope::Review, Scope::Edit]),
            (Self::document_tools(), &[Scope::Edit]),
            (Self::project_tools(), &[Scope::Edit]),
            (Self::version_tools(), &[Scope::Edit]),
            (Self::git_tools(), &[Scope::Git]),
        ]
    }
}
