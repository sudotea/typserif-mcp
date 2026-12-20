use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{Html, IntoResponse, Response};

const STYLE: &str = include_str!("page.css");

pub struct CodeForm<'a> {
    pub app: &'a str,
    pub returns_to: &'a str,
    pub connect_page: &'a str,
    pub request: &'a str,
    pub problem: Option<&'a str>,
    pub nonce: &'a str,
}

fn escaped(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => safe.push_str("&amp;"),
            '<' => safe.push_str("&lt;"),
            '>' => safe.push_str("&gt;"),
            '"' => safe.push_str("&quot;"),
            '\'' => safe.push_str("&#39;"),
            other => safe.push(other),
        }
    }
    safe
}

fn document(status: StatusCode, nonce: &str, form_targets: &str, content: &str) -> Response {
    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>Connect to Typserif</title>\
         <style nonce=\"{nonce}\">{STYLE}</style></head><body><main>{content}</main></body></html>"
    );
    let policy = format!("default-src 'none'; style-src 'nonce-{nonce}'; form-action {form_targets}; base-uri 'none'; frame-ancestors 'none'");
    let Ok(policy) = HeaderValue::from_str(&policy) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let headers = [
        (header::CONTENT_SECURITY_POLICY, policy),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        (header::REFERRER_POLICY, HeaderValue::from_static("no-referrer")),
        (header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
        (header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY")),
    ];
    (status, headers, Html(html)).into_response()
}

pub fn code_form(status: StatusCode, form: &CodeForm) -> Response {
    let app = if form.app.is_empty() { "An app".to_string() } else { format!("\"{}\"", escaped(form.app)) };
    let problem = form.problem.map(|problem| format!("<p class=\"problem\" role=\"alert\">{}</p>", escaped(problem))).unwrap_or_default();
    let content = format!(
        "<h1>Connect to Typserif</h1>\
         <p><strong>{app}</strong> wants to use your documents. You will be sent back to <strong>{returns_to}</strong>.</p>{problem}\
         <ol><li><a href=\"{connect_page}\" target=\"_blank\" rel=\"noopener noreferrer\">Open Typserif</a>, choose what the app may do, and get a code.</li>\
         <li>Enter the code here.</li></ol>\
         <form method=\"post\" action=\"/authorize\"><input type=\"hidden\" name=\"request\" value=\"{request}\">\
         <label for=\"code\">Code</label><input id=\"code\" name=\"code\" required maxlength=\"20\" autocomplete=\"off\" autocapitalize=\"characters\" spellcheck=\"false\" placeholder=\"XXXX-XXXX\" autofocus>\
         <button type=\"submit\">Connect</button></form>\
         <p class=\"note\">Only continue if you started this yourself in the app. If someone sent you here, close this page.</p>",
        returns_to = escaped(form.returns_to),
        connect_page = escaped(form.connect_page),
        request = escaped(form.request),
    );
    document(status, form.nonce, &format!("'self' {}", form.returns_to), &content)
}

pub fn stopped(message: &str, nonce: &str) -> Response {
    document(StatusCode::BAD_REQUEST, nonce, "'none'", &format!("<h1>This link does not work</h1><p>{}</p>", escaped(message)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_add_markup() {
        assert_eq!(escaped("<b a=\"1\" c='2'>&"), "&lt;b a=&quot;1&quot; c=&#39;2&#39;&gt;&amp;");
    }
}
