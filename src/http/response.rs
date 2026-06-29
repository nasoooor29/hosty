use std::collections::HashMap;

use crate::http::models::StatusCode;

#[derive(Debug, Clone)]
pub struct Response {
    pub version: String,
    pub status: StatusCode,
    pub headers: HashMap<String, String>,
    pub set_cookies: Vec<String>,
    pub body: Vec<u8>,
}

impl Response {
    pub fn new(status: StatusCode, content_type: &str, body: Vec<u8>) -> Self {
        let mut headers = HashMap::new();
        headers.insert("Content-Length".to_string(), body.len().to_string());
        headers.insert("Content-Type".to_string(), content_type.to_string());
        headers.insert("Connection".to_string(), "close".to_string());
        Self {
            version: "HTTP/1.1".to_string(),
            status,
            headers,
            set_cookies: Vec::new(),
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

    pub fn add_cookie(&mut self, name: &str, value: &str, attributes: &[(&str, &str)]) {
        let cookie_prefix = format!("{name}=");
        let mut cookie = format!("{name}={value}");

        for (key, value) in attributes {
            if value.is_empty() {
                cookie.push_str(&format!("; {key}"));
            } else {
                cookie.push_str(&format!("; {key}={value}"));
            }
        }

        if let Some(existing) = self.headers.remove("Set-Cookie") {
            if !existing.trim_start().starts_with(&cookie_prefix) {
                self.set_cookies.push(existing);
            }
        }

        if let Some(index) = self
            .set_cookies
            .iter()
            .position(|existing| existing.trim_start().starts_with(&cookie_prefix))
        {
            self.set_cookies[index] = cookie;
        } else {
            self.set_cookies.push(cookie);
        }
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

        for cookie in &self.set_cookies {
            let line = format!("Set-Cookie: {cookie}\r\n");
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
    fn add_cookie_emits_set_cookie_header() {
        let mut response = Response::text_response(StatusCode::Ok, "ok");

        response.add_cookie("session", "abc", &[("Path", "/"), ("HttpOnly", "")]);
        let bytes = String::from_utf8(response.to_bytes()).unwrap();

        assert!(bytes.contains("Set-Cookie: session=abc; Path=/; HttpOnly\r\n"));
    }

    #[test]
    fn add_cookie_replaces_existing_cookie_with_same_name() {
        let mut response = Response::text_response(StatusCode::Ok, "ok");

        response.add_cookie("session", "abc", &[]);
        response.add_cookie("session", "def", &[]);

        assert_eq!(response.set_cookies, vec!["session=def".to_string()]);
    }
}
