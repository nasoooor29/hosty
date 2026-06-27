use std::collections::HashMap;

use crate::http::models::{HttpMethod, StatusCode};

#[derive(Debug, Clone)]
pub struct Data {
    pub body: Vec<u8>,
    pub query_params: HashMap<String, String>,
    pub cookies: HashMap<String, String>,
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

        let cookies = headers
            .get("Cookie")
            .map(|cookie_header| {
                cookie_header
                    .split(';')
                    .filter_map(|cookie| cookie.split_once('='))
                    .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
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
                query_params,
                cookies,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_method_path_version_headers_and_query_params() {
        let request = Request::from_bytes(
            b"GET /search?q=rust&page=1 HTTP/1.1\r\nHost: example.com\r\nAccept: */*\r\n\r\n",
        )
        .unwrap();

        assert_eq!(request.method, HttpMethod::Get);
        assert_eq!(request.path, "/search");
        assert_eq!(request.version, "HTTP/1.1");
        assert_eq!(
            request.headers.get("Host"),
            Some(&" example.com".to_string())
        );
        assert_eq!(request.headers.get("Accept"), Some(&" */*".to_string()));
        assert_eq!(
            request.data.query_params.get("q"),
            Some(&"rust".to_string())
        );
        assert_eq!(
            request.data.query_params.get("page"),
            Some(&"1".to_string())
        );
        assert!(request.data.body.is_empty());
    }

    #[test]
    fn parses_requests_without_headers_or_query_params() {
        let request = Request::from_bytes(b"DELETE /files/readme.txt HTTP/1.0\r\n\r\n").unwrap();

        assert_eq!(request.method, HttpMethod::Delete);
        assert_eq!(request.path, "/files/readme.txt");
        assert_eq!(request.version, "HTTP/1.0");
        assert!(request.headers.is_empty());
        assert!(request.data.query_params.is_empty());
        assert!(request.data.cookies.is_empty());
    }

    #[test]
    fn parses_cookies_from_cookie_header() {
        let request = Request::from_bytes(
            b"GET /dashboard HTTP/1.1\r\nCookie: session=abc123; theme=dark; user_id=42\r\n\r\n",
        )
        .unwrap();

        assert_eq!(request.data.cookies.get("session"), Some(&"abc123".to_string()));
        assert_eq!(request.data.cookies.get("theme"), Some(&"dark".to_string()));
        assert_eq!(request.data.cookies.get("user_id"), Some(&"42".to_string()));
    }

    #[test]
    fn trims_cookie_names_and_values() {
        let request = Request::from_bytes(
            b"GET / HTTP/1.1\r\nCookie: session = abc123 ; theme = dark \r\n\r\n",
        )
        .unwrap();

        assert_eq!(request.data.cookies.get("session"), Some(&"abc123".to_string()));
        assert_eq!(request.data.cookies.get("theme"), Some(&"dark".to_string()));
    }

    #[test]
    fn ignores_malformed_cookie_segments() {
        let request = Request::from_bytes(
            b"GET / HTTP/1.1\r\nCookie: session=abc123; invalid; theme=dark\r\n\r\n",
        )
        .unwrap();

        assert_eq!(request.data.cookies.len(), 2);
        assert_eq!(request.data.cookies.get("session"), Some(&"abc123".to_string()));
        assert_eq!(request.data.cookies.get("theme"), Some(&"dark".to_string()));
    }

    #[test]
    fn keeps_unknown_methods_in_request() {
        let request = Request::from_bytes(b"PATCH /items HTTP/1.1\r\n\r\n").unwrap();

        assert_eq!(request.method, HttpMethod::Unknown("PATCH".to_string()));
    }

    #[test]
    fn rejects_invalid_utf8() {
        let err = Request::from_bytes(&[0xff, 0xfe, 0xfd]).unwrap_err();

        assert!(matches!(err, StatusCode::BadRequest));
    }

    #[test]
    fn rejects_malformed_request_lines() {
        let missing_version = Request::from_bytes(b"GET /\r\n\r\n").unwrap_err();
        let extra_part = Request::from_bytes(b"GET / HTTP/1.1 unexpected\r\n\r\n").unwrap_err();

        assert!(matches!(missing_version, StatusCode::BadRequest));
        assert!(matches!(extra_part, StatusCode::BadRequest));
    }

    #[test]
    fn rejects_unsupported_http_versions() {
        let err = Request::from_bytes(b"GET / HTTP/2\r\n\r\n").unwrap_err();

        assert!(matches!(err, StatusCode::VersionNotSupported));
    }
}
