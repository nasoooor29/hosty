use std::collections::HashMap;

use crate::http::models::{HttpMethod, StatusCode};

#[derive(Debug, Clone)]
pub struct Data {
    pub body: Vec<u8>,
    pub queryParams: HashMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct Request {
    pub method: HttpMethod,
    pub path: String,
    // pub query: String,
    pub version: String,
    pub headers: HashMap<String, String>,
    pub data: Data,
}

impl Request {
    pub fn from_bytes(buf: &[u8]) -> Result<Request, StatusCode> {
        let text = std::str::from_utf8(buf).map_err(|_| StatusCode::BadRequest)?;
        let mut lines = text.split("\r\n");

        let request_line = lines.next().ok_or(StatusCode::BadRequest)?;
        let mut parts = request_line.split_whitespace();
        let method = parts.next().ok_or(StatusCode::BadRequest)?;
        let raw_path = parts.next().ok_or(StatusCode::BadRequest)?;
        let version = parts.next().ok_or(StatusCode::BadRequest)?;

        if parts.next().is_some() {
            return Err(StatusCode::BadRequest);
        }

        if version != "HTTP/1.1" && version != "HTTP/1.0" {
            return Err(StatusCode::VersionNotSupported);
        }

        let mut headers = HashMap::new();
        for line in lines {
            if line.is_empty() {
                break;
            }

            if let Some((name, value)) = line.split_once(':') {
                headers.insert(name.to_string(), value.to_string());
            }
        }

        let path = raw_path
            .split_once('?')
            .map(|(p, _)| p)
            .unwrap_or(raw_path)
            .to_string();

        // parse query parameters
        let query_params = raw_path
            .split_once('?')
            .map(|(_, q)| {
                q.split('&')
                    .filter_map(|pair| pair.split_once('='))
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect::<HashMap<String, String>>()
            })
            .unwrap_or_else(HashMap::new);

        Ok(Request {
            method: HttpMethod::from_str(method),
            path,
            version: version.to_string(),
            headers,
            data: Data {
                body: Vec::new(),
                queryParams: query_params,
            },
        })
    }
}
