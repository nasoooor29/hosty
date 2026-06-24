use std::collections::HashMap;

use crate::http::models::{Data, HttpMethod, Request, StatusCode};

pub fn parse_request(header_bytes: &[u8], body: &[u8]) -> Result<Request, (StatusCode, String)> {
    let bad_request = |reason: &str| (StatusCode::BadRequest, reason.to_string());
    let text = std::str::from_utf8(header_bytes)
        .map_err(|_| bad_request("request headers are not valid UTF-8"))?;
    let mut lines = text.split("\r\n");

    let request_line = lines
        .next()
        .ok_or_else(|| bad_request("missing request line"))?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| bad_request("missing HTTP method"))?;
    let raw_path = parts
        .next()
        .ok_or_else(|| bad_request("missing request path"))?;
    let version = parts
        .next()
        .ok_or_else(|| bad_request("missing HTTP version"))?;

    if parts.next().is_some() {
        return Err(bad_request("request line has extra fields"));
    }

    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err((
            StatusCode::VersionNotSupported,
            "unsupported HTTP version".to_string(),
        ));
    }

    let method = HttpMethod::from_str(method);
    if matches!(method, HttpMethod::Post) && body.is_empty() {
        return Err(bad_request("POST request requires a non-empty body"));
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

    let (path, query) = raw_path
        .split_once('?')
        .map(|(p, q)| (p.to_string(), q.to_string()))
        .unwrap_or((raw_path.to_string(), String::new()));

    Ok(Request {
        method,
        path,
        query,
        version: version.to_string(),
        headers,
        data: Data {
            body: body.to_vec(),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_get_request_with_query_headers_and_body() {
        let headers = b"GET /search?q=rust HTTP/1.1\r\nHost: example.com\r\nAccept: */*\r\n\r\n";
        let body = b"ignored for get";

        let request = parse_request(headers, body).expect("request should parse");

        assert_eq!(request.method, HttpMethod::Get);
        assert_eq!(request.path, "/search");
        assert_eq!(request.query, "q=rust");
        assert_eq!(request.version, "HTTP/1.1");
        assert_eq!(
            request.headers.get("Host"),
            Some(&" example.com".to_string())
        );
        assert_eq!(request.headers.get("Accept"), Some(&" */*".to_string()));
        assert_eq!(request.data.body, body);
    }

    #[test]
    fn parses_post_request_with_body() {
        let headers = b"POST /items HTTP/1.0\r\nContent-Type: application/json\r\n\r\n";
        let body = br#"{"name":"hosty"}"#;

        let request = parse_request(headers, body).expect("request should parse");

        assert_eq!(request.method, HttpMethod::Post);
        assert_eq!(request.path, "/items");
        assert_eq!(request.query, "");
        assert_eq!(request.version, "HTTP/1.0");
        assert_eq!(request.data.body, body);
    }

    #[test]
    fn keeps_unknown_methods() {
        let request = parse_request(b"PATCH /items/1 HTTP/1.1\r\n\r\n", b"")
            .expect("unknown methods should still parse");

        assert_eq!(request.method, HttpMethod::Unknown("PATCH".to_string()));
    }

    #[test]
    fn rejects_invalid_utf8_headers() {
        let error = parse_request(&[0xff], b"").expect_err("invalid UTF-8 should fail");

        assert_eq!(error.0.code(), 400);
        assert_eq!(error.1, "request headers are not valid UTF-8");
    }

    #[test]
    fn rejects_request_line_with_extra_fields() {
        let error = parse_request(b"GET / HTTP/1.1 extra\r\n\r\n", b"")
            .expect_err("extra fields should fail");

        assert_eq!(error.0.code(), 400);
        assert_eq!(error.1, "request line has extra fields");
    }

    #[test]
    fn rejects_unsupported_http_version() {
        let error = parse_request(b"GET / HTTP/2\r\n\r\n", b"")
            .expect_err("unsupported version should fail");

        assert_eq!(error.0.code(), 505);
        assert_eq!(error.1, "unsupported HTTP version");
    }

    #[test]
    fn rejects_post_without_body() {
        let error = parse_request(b"POST /items HTTP/1.1\r\n\r\n", b"")
            .expect_err("empty POST should fail");

        assert_eq!(error.0.code(), 400);
        assert_eq!(error.1, "POST request requires a non-empty body");
    }
}
