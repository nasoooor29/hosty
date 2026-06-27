use serde::Deserialize;

use crate::http::{models::StatusCode, response::Response, router::Handler};

#[derive(Debug, Clone, Deserialize)]
pub struct RedirectConfig {
    pub status_code: u16,
    pub target: String,
}

pub fn handler(config: RedirectConfig) -> Handler {
    let status = StatusCode::from_u16(config.status_code).unwrap_or(StatusCode::Found);
    let target = config.target;

    Box::new(move |_request| {
        let mut response = Response::new(status, "text/plain", Vec::new());
        response
            .headers
            .insert("Location".to_string(), target.clone());
        response
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::http::{
        models::HttpMethod,
        request::{Data, Request},
    };

    #[test]
    fn creates_redirect_handler_from_config() {
        let handler = handler(RedirectConfig {
            status_code: 301,
            target: "http://127.0.0.1:8080/".to_string(),
        });
        let request = Request {
            method: HttpMethod::Get,
            path: "/redirect".to_string(),
            query: String::new(),
            version: "HTTP/1.1".to_string(),
            headers: HashMap::new(),
            data: Data {
                body: Vec::new(),
                query_params: HashMap::new(),
                cookies: HashMap::new(),
                session_id: None,
            },
        };

        let response = handler(&request);

        assert_eq!(response.status, StatusCode::MovedPermanently);
        assert_eq!(
            response.headers.get("Location"),
            Some(&"http://127.0.0.1:8080/".to_string())
        );
    }
}
