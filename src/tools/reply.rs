use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use rmcp::model::{ContentBlock, IntoContents};
use serde_json::{Map, Value};

pub enum Reply {
    Data(Value),
    Text { about: Value, content: String },
    Picture(Vec<u8>),
}

impl IntoContents for Reply {
    fn into_contents(self) -> Vec<ContentBlock> {
        match self {
            Self::Data(value) => vec![ContentBlock::text(value.to_string())],
            Self::Text { about, content } => vec![ContentBlock::text(about.to_string()), ContentBlock::text(content)],
            Self::Picture(png) => vec![ContentBlock::image(BASE64.encode(png), "image/png")],
        }
    }
}

pub fn only(item: &Value, fields: &[&str]) -> Value {
    let found = fields.iter().filter_map(|field| item.get(*field).filter(|value| !value.is_null()).map(|value| (field.to_string(), value.clone())));
    Value::Object(found.collect::<Map<_, _>>())
}

pub fn rows(items: &Value, fields: &[&str]) -> Vec<Value> {
    items.as_array().into_iter().flatten().map(|item| only(item, fields)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn answers_leave_out_what_was_not_asked_for() {
        let items = json!([{ "id": "1", "title": "Report", "folder_id": null, "thumbnail": "long" }]);
        assert_eq!(rows(&items, &["id", "title", "folder_id"]), [json!({ "id": "1", "title": "Report" })]);
    }
}
