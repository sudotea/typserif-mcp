use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::api::Session;
use crate::problem::Problem;

#[derive(Deserialize, JsonSchema)]
pub struct TextTarget {
    #[schemars(description = "Id of the document. Leave out for a project file.")]
    document_id: Option<String>,
    #[schemars(description = "Id of the project the file is in")]
    project_id: Option<String>,
    #[schemars(description = "Path of the project file, such as chapters/intro.typ, or its id")]
    file: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct ItemTarget {
    #[schemars(description = "Id of the document. Send this or project_id.")]
    document_id: Option<String>,
    #[schemars(description = "Id of the project. Send this or document_id.")]
    project_id: Option<String>,
}

pub enum Item {
    Document(String),
    Project(String),
}

pub enum Text {
    Document(String),
    ProjectFile { project_id: String, file_id: String },
}

pub struct Loaded {
    pub content: String,
    pub hash: String,
}

fn given(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

impl ItemTarget {
    pub fn item(self) -> Result<Item, Problem> {
        match (given(self.document_id), given(self.project_id)) {
            (Some(id), None) => Ok(Item::Document(id)),
            (None, Some(id)) => Ok(Item::Project(id)),
            _ => Err(Problem::new("Send either document_id or project_id")),
        }
    }
}

impl Item {
    pub fn path<'a>(&'a self, rest: &[&'a str]) -> Vec<&'a str> {
        let (kind, id) = match self {
            Self::Document(id) => ("documents", id),
            Self::Project(id) => ("projects", id),
        };
        [kind, id.as_str()].into_iter().chain(rest.iter().copied()).collect()
    }
}

pub async fn file_id(session: &Session, project_id: &str, file: &str) -> Result<String, Problem> {
    if uuid_like(file) {
        return Ok(file.to_string());
    }
    let project = session.get(&["projects", project_id]).await?;
    let files = project["files"].as_array().map(Vec::as_slice).unwrap_or_default();
    let wanted = file.trim_start_matches("./");
    let found = files.iter().find(|known| known["path"] == wanted).and_then(|known| known["id"].as_str());
    found.map(str::to_string).ok_or_else(|| {
        let paths: Vec<&str> = files.iter().filter_map(|known| known["path"].as_str()).take(50).collect();
        Problem::new(format!("The project has no file at '{file}'. Its files are: {}", paths.join(", ")))
    })
}

fn uuid_like(value: &str) -> bool {
    value.len() == 36 && value.bytes().enumerate().all(|(index, byte)| if matches!(index, 8 | 13 | 18 | 23) { byte == b'-' } else { byte.is_ascii_hexdigit() })
}

impl TextTarget {
    pub async fn text(self, session: &Session) -> Result<Text, Problem> {
        match (given(self.document_id), given(self.project_id), given(self.file)) {
            (Some(id), None, None) => Ok(Text::Document(id)),
            (None, Some(project_id), Some(file)) => {
                let file_id = file_id(session, &project_id, &file).await?;
                Ok(Text::ProjectFile { project_id, file_id })
            }
            _ => Err(Problem::new("Send either document_id, or project_id and file")),
        }
    }
}

impl Text {
    pub fn path<'a>(&'a self, rest: &[&'a str]) -> Vec<&'a str> {
        let start = match self {
            Self::Document(id) => vec!["documents", id.as_str()],
            Self::ProjectFile { project_id, file_id } => vec!["projects", project_id.as_str(), "files", file_id.as_str()],
        };
        start.into_iter().chain(rest.iter().copied()).collect()
    }

    pub async fn load(&self, session: &Session) -> Result<Loaded, Problem> {
        let found = session.get_with(&self.path(&[]), &[("format", "json")]).await?;
        match (found["content"].as_str(), found["hash"].as_str()) {
            (Some(content), Some(hash)) => Ok(Loaded { content: content.to_string(), hash: hash.to_string() }),
            _ => Err(Problem::new("This is not a text file")),
        }
    }

    pub async fn check(&self, session: &Session) -> Result<Value, Problem> {
        match self {
            Self::Document(id) => session.post(&["documents", id, "check"], &json!({})).await,
            Self::ProjectFile { project_id, .. } => session.post(&["projects", project_id, "check"], &json!({})).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_complete_ids_count_as_ids() {
        assert!(uuid_like("17fa2c1e-0000-4000-8000-00000000abcd"));
        assert!(!uuid_like("main.typ") && !uuid_like("17fa2c1e-0000-4000-8000-00000000abc/"));
    }

    #[test]
    fn an_item_is_one_thing() {
        let both = ItemTarget { document_id: Some("a".to_string()), project_id: Some("b".to_string()) };
        assert!(both.item().is_err());
        let project = ItemTarget { document_id: Some(" ".to_string()), project_id: Some("b".to_string()) }.item().unwrap();
        assert_eq!(project.path(&["versions"]), ["projects", "b", "versions"]);
    }
}
