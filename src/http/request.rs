use std::collections::HashMap;

use crate::http::models::{HttpMethod, StatusCode};
use crate::utils::requests::find_header_end;

#[derive(Debug, Clone)]
pub struct Data {
    pub body: Vec<u8>,
    #[allow(dead_code)]
    pub query_params: HashMap<String, String>,
    #[allow(dead_code)]
    pub cookies: HashMap<String, String>,
    #[allow(dead_code)]
    pub session_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Request {
    pub method: HttpMethod,
    pub path: String,
    pub query: String,
    #[allow(dead_code)]
    pub version: String,
    #[allow(dead_code)]
    pub headers: HashMap<String, String>,
    pub data: Data,
}

impl Request {
    pub fn complete_len(buf: &[u8], body_size_limit: usize) -> Result<Option<usize>, StatusCode> {
        let Some(header_end) = find_header_end(buf) else {
            return Ok(None);
        };

        let headers = parse_header_bytes(&buf[..header_end])?;
        let body = &buf[header_end..];

        if header_value(&headers, "Transfer-Encoding")
            .map(|value| value.to_ascii_lowercase().contains("chunked"))
            .unwrap_or(false)
        {
            return decode_chunked_body(body, Some(body_size_limit))
                .map(|decoded| decoded.map(|(_, consumed)| header_end + consumed));
        }

        let content_length = header_value(&headers, "Content-Length")
            .map(|value| {
                value
                    .trim()
                    .parse::<usize>()
                    .map_err(|_| StatusCode::BadRequest)
            })
            .transpose()?
            .unwrap_or(0);

        if content_length > body_size_limit {
            return Err(StatusCode::PayloadTooLarge);
        }

        if body.len() < content_length {
            Ok(None)
        } else {
            Ok(Some(header_end + content_length))
        }
    }

    pub fn from_bytes(buf: &[u8]) -> Result<Request, StatusCode> {
        let header_end = find_header_end(buf).ok_or(StatusCode::BadRequest)?;
        let text = std::str::from_utf8(&buf[..header_end]).map_err(|_| StatusCode::BadRequest)?;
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

        let (path, query) = raw_path
            .split_once('?')
            .map(|(p, q)| (p.to_string(), q.to_string()))
            .unwrap_or_else(|| (raw_path.to_string(), String::new()));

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

        let body_bytes = &buf[header_end..];
        let body = if header_value(&headers, "Transfer-Encoding")
            .map(|value| value.to_ascii_lowercase().contains("chunked"))
            .unwrap_or(false)
        {
            decode_chunked_body(body_bytes, None)?
                .map(|(body, _)| body)
                .ok_or(StatusCode::BadRequest)?
        } else {
            let content_length = header_value(&headers, "Content-Length")
                .map(|value| {
                    value
                        .trim()
                        .parse::<usize>()
                        .map_err(|_| StatusCode::BadRequest)
                })
                .transpose()?
                .unwrap_or(0);

            if body_bytes.len() < content_length {
                return Err(StatusCode::BadRequest);
            }

            body_bytes[..content_length].to_vec()
        };

        Ok(Request {
            method: HttpMethod::from_str(method),
            path,
            query,
            version: version.to_string(),
            headers,
            data: Data {
                body,
                query_params,
                cookies,
                session_id: None,
            },
        })
    }
}

fn parse_header_bytes(buf: &[u8]) -> Result<HashMap<String, String>, StatusCode> {
    let text = std::str::from_utf8(buf).map_err(|_| StatusCode::BadRequest)?;
    let mut lines = text.split("\r\n");
    lines.next().ok_or(StatusCode::BadRequest)?;

    let mut headers = HashMap::new();
    for line in lines {
        if line.is_empty() {
            break;
        }

        if let Some((name, value)) = line.split_once(':') {
            headers.insert(name.to_string(), value.to_string());
        }
    }

    Ok(headers)
}

fn header_value<'a>(headers: &'a HashMap<String, String>, name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

fn decode_chunked_body(
    buf: &[u8],
    body_size_limit: Option<usize>,
) -> Result<Option<(Vec<u8>, usize)>, StatusCode> {
    let mut body = Vec::new();
    let mut pos = 0;

    loop {
        let Some(line_end) = find_crlf(&buf[pos..]) else {
            return Ok(None);
        };

        let size_line =
            std::str::from_utf8(&buf[pos..pos + line_end]).map_err(|_| StatusCode::BadRequest)?;
        let size = usize::from_str_radix(size_line.split(';').next().unwrap_or("").trim(), 16)
            .map_err(|_| StatusCode::BadRequest)?;
        let data_start = pos + line_end + 2;

        if size == 0 {
            if buf.len() < data_start + 2 {
                return Ok(None);
            }

            if &buf[data_start..data_start + 2] == b"\r\n" {
                return Ok(Some((body, data_start + 2)));
            }

            let Some(trailer_end) = find_header_end(&buf[data_start..]) else {
                return Ok(None);
            };

            return Ok(Some((body, data_start + trailer_end)));
        }

        let chunk_end = data_start.checked_add(size).ok_or(StatusCode::BadRequest)?;
        if body_size_limit
            .map(|limit| body.len().saturating_add(size) > limit)
            .unwrap_or(false)
        {
            return Err(StatusCode::PayloadTooLarge);
        }

        if buf.len() < chunk_end + 2 {
            return Ok(None);
        }

        if &buf[chunk_end..chunk_end + 2] != b"\r\n" {
            return Err(StatusCode::BadRequest);
        }

        body.extend_from_slice(&buf[data_start..chunk_end]);
        pos = chunk_end + 2;
    }
}

fn find_crlf(buf: &[u8]) -> Option<usize> {
    buf.windows(2).position(|w| w == b"\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY_SIZE_LIMIT: usize = 1024;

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
    fn parses_content_length_body() {
        let request = Request::from_bytes(
            b"POST /upload HTTP/1.1\r\nHost: example.com\r\nContent-Length: 11\r\n\r\nhello world",
        )
        .unwrap();

        assert_eq!(request.method, HttpMethod::Post);
        assert_eq!(request.path, "/upload");
        assert_eq!(request.data.body, b"hello world");
    }

    #[test]
    fn detects_incomplete_content_length_body() {
        let len = Request::complete_len(
            b"POST /upload HTTP/1.1\r\nContent-Length: 11\r\n\r\nhello",
            BODY_SIZE_LIMIT,
        )
        .unwrap();

        assert_eq!(len, None);
    }

    #[test]
    fn detects_complete_content_length_body() {
        let len = Request::complete_len(
            b"POST /upload HTTP/1.1\r\nContent-Length: 11\r\n\r\nhello worldextra",
            BODY_SIZE_LIMIT,
        )
        .unwrap();

        assert_eq!(len, Some(56));
    }

    #[test]
    fn rejects_content_length_over_body_size_limit() {
        let err = Request::complete_len(
            b"POST /upload HTTP/1.1\r\nContent-Length: 11\r\n\r\nhello world",
            10,
        )
        .unwrap_err();

        assert!(matches!(err, StatusCode::PayloadTooLarge));
    }

    #[test]
    fn parses_chunked_body() {
        let request = Request::from_bytes(
            b"POST /upload HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n",
        )
        .unwrap();

        assert_eq!(request.data.body, b"hello world");
    }

    #[test]
    fn detects_incomplete_chunked_body() {
        let len = Request::complete_len(
            b"POST /upload HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n wor",
            BODY_SIZE_LIMIT,
        )
        .unwrap();

        assert_eq!(len, None);
    }

    #[test]
    fn detects_complete_chunked_body() {
        let len = Request::complete_len(
            b"POST /upload HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\nextra",
            BODY_SIZE_LIMIT,
        )
        .unwrap();

        assert_eq!(len, Some(79));
    }

    #[test]
    fn rejects_chunked_body_over_body_size_limit() {
        let err = Request::complete_len(
            b"POST /upload HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n",
            10,
        )
        .unwrap_err();

        assert!(matches!(err, StatusCode::PayloadTooLarge));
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

        assert_eq!(
            request.data.cookies.get("session"),
            Some(&"abc123".to_string())
        );
        assert_eq!(request.data.cookies.get("theme"), Some(&"dark".to_string()));
        assert_eq!(request.data.cookies.get("user_id"), Some(&"42".to_string()));
    }

    #[test]
    fn trims_cookie_names_and_values() {
        let request = Request::from_bytes(
            b"GET / HTTP/1.1\r\nCookie: session = abc123 ; theme = dark \r\n\r\n",
        )
        .unwrap();

        assert_eq!(
            request.data.cookies.get("session"),
            Some(&"abc123".to_string())
        );
        assert_eq!(request.data.cookies.get("theme"), Some(&"dark".to_string()));
    }

    #[test]
    fn ignores_malformed_cookie_segments() {
        let request = Request::from_bytes(
            b"GET / HTTP/1.1\r\nCookie: session=abc123; invalid; theme=dark\r\n\r\n",
        )
        .unwrap();

        assert_eq!(request.data.cookies.len(), 2);
        assert_eq!(
            request.data.cookies.get("session"),
            Some(&"abc123".to_string())
        );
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
