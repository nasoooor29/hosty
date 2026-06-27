use std::collections::HashMap;

use crate::http::models::StatusCode;

#[derive(Debug, Clone)]
pub struct Response {
    pub version: String,
    pub status: StatusCode,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn new(status: StatusCode, content_type: &str, body: Vec<u8>) -> Self {
        let mut headers = HashMap::new();
        headers.insert("Content-Length".to_string(), body.len().to_string());
        headers.insert("Content-Type".to_string(), content_type.to_string());
        Self {
            version: "HTTP/1.1".to_string(),
            status,
            headers,
            body,
        }
    }

    pub fn new_not_found() -> Self {
        Self::new(
            StatusCode::NotFound,
            "text/plain",
            b"404 Not Found".to_vec(),
        )
    }
    pub fn error_response(status: StatusCode) -> Self {
        let body = format!("{} {}", status.code(), status.reason());
        Self::new(status, "text/plain", body.into_bytes())
    }
    pub fn text_response(status: StatusCode, text: &str) -> Self {
        Self::new(status, "text/plain", text.as_bytes().to_vec())
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let status_line = format!(
            "{} {} {}\r\n",
            self.version,
            self.status.code(),
            self.status.reason()
        );
        out.extend_from_slice(status_line.as_bytes());

        for (k, v) in self.headers.iter() {
            let line = format!("{k}: {v}\r\n");
            out.extend_from_slice(line.as_bytes());
        }

        out.extend_from_slice(b"\r\n");
        out.extend_from_slice(&self.body);
        out
    }
}
