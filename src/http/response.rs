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

    pub fn error_response(status: StatusCode) -> Self {
        let body = format!("{} {}", status.code(), status.reason());
        Self::new(status, "text/plain", body.into_bytes())
    }
    pub fn text_response(status: StatusCode, text: &str) -> Self {
        Self::new(status, "text/plain", text.as_bytes().to_vec())
    }

    pub fn redirect(location: &str) -> Self {
        let mut response = Self::new(StatusCode::Found, "text/plain", Vec::new());
        response
            .headers
            .insert("Location".to_string(), location.to_string());
        response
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_sets_found_status_and_location_header() {
        let response = Response::redirect("/");

        assert_eq!(response.status, StatusCode::Found);
        assert_eq!(response.headers.get("Location"), Some(&"/".to_string()));
        assert_eq!(
            response.headers.get("Content-Length"),
            Some(&"0".to_string())
        );
    }
}
