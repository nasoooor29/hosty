use std::{
    collections::HashMap,
    io::{self, Write},
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use serde::Deserialize;

use crate::http::{models::StatusCode, request::Request, response::Response, router::Handler};

const CGI_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Deserialize)]
pub struct CgiConfig {
    pub script_path: String,
    pub cgi_interpreter: String,
}

pub struct ScriptOutput {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub fn handler(config: CgiConfig) -> Handler {
    let script = Path::new(&config.script_path).to_path_buf();
    let interpreter = config.cgi_interpreter;

    Box::new(
        move |request| match run_script(&interpreter, &script, request) {
            Ok(output) => response_from_script_output(output),
            Err(_) => Response::error_response(StatusCode::InternalServerError),
        },
    )
}

fn run_script(interpreter: &str, script: &Path, request: &Request) -> io::Result<ScriptOutput> {
    let abs_path = std::fs::canonicalize(script)?;
    let work_dir = abs_path.parent().unwrap_or_else(|| Path::new("."));

    let mut cmd = Command::new(interpreter);
    cmd.arg(&abs_path)
        .current_dir(work_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GATEWAY_INTERFACE", "CGI/1.1")
        .env("SERVER_PROTOCOL", request.version.as_str())
        .env("REQUEST_METHOD", request.method.to_string())
        .env("QUERY_STRING", request.query.as_str())
        .env("CONTENT_LENGTH", request.data.body.len().to_string())
        .env("SCRIPT_FILENAME", abs_path.to_string_lossy().as_ref())
        .env("PATH_INFO", request.path.as_str());

    if let Some(content_type) = header_value(&request.headers, "Content-Type") {
        cmd.env("CONTENT_TYPE", content_type.trim());
    }

    if let Some(host) = header_value(&request.headers, "Host") {
        let mut split = host.trim().splitn(2, ':');
        cmd.env("SERVER_NAME", split.next().unwrap_or("localhost"));
        cmd.env("SERVER_PORT", split.next().unwrap_or("80"));
    }

    for (key, value) in &request.headers {
        let env_key = format!("HTTP_{}", key.to_uppercase().replace('-', "_"));
        cmd.env(env_key, value.trim());
    }

    let mut child = cmd.spawn()?;

    if !request.data.body.is_empty() {
        if let Some(stdin) = child.stdin.as_mut() {
            let _ = stdin.write_all(&request.data.body);
        }
    }
    drop(child.stdin.take());

    let deadline = Instant::now() + CGI_TIMEOUT;
    loop {
        match child.try_wait()? {
            Some(_) => {
                let out = child.wait_with_output()?;
                if !out.status.success() {
                    eprintln!("[cgi] stderr: {}", String::from_utf8_lossy(&out.stderr));
                }
                return Ok(decode_output(&out.stdout));
            }
            None => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "CGI script exceeded time limit",
                    ));
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

fn response_from_script_output(output: ScriptOutput) -> Response {
    let status = StatusCode::from_u16(output.status).unwrap_or(StatusCode::Ok);
    let mut response = Response::new(status, "text/html", output.body);

    for (name, value) in output.headers {
        if name.eq_ignore_ascii_case("set-cookie") {
            response.set_cookies.push(value);
        } else {
            response.headers.insert(name, value);
        }
    }

    response.headers.insert(
        "Content-Length".to_string(),
        response.body.len().to_string(),
    );
    response
}

fn decode_output(raw: &[u8]) -> ScriptOutput {
    let text = String::from_utf8_lossy(raw);
    let sep = text
        .find("\r\n\r\n")
        .map(|p| (p, p + 4))
        .or_else(|| text.find("\n\n").map(|p| (p, p + 2)));

    let (hend, bstart) = match sep {
        Some(s) => s,
        None => {
            return ScriptOutput {
                status: 200,
                headers: vec![("Content-Type".to_string(), "text/html".to_string())],
                body: raw.to_vec(),
            };
        }
    };

    let mut status = 200;
    let mut headers = Vec::new();

    for line in text[..hend].lines() {
        if let Some(colon) = line.find(':') {
            let name = line[..colon].trim();
            let value = line[colon + 1..].trim().to_string();

            if name.eq_ignore_ascii_case("status") {
                status = value
                    .split_whitespace()
                    .next()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(200);
            } else {
                headers.push((name.to_string(), value));
            }
        }
    }

    if !headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("content-type"))
    {
        headers.push(("Content-Type".to_string(), "text/html".to_string()));
    }

    ScriptOutput {
        status,
        headers,
        body: raw[bstart..].to_vec(),
    }
}

fn header_value<'a>(headers: &'a HashMap<String, String>, name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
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
    fn decodes_cgi_headers_status_and_body() {
        let output = decode_output(b"Status: 201 Created\r\nContent-Type: text/plain\r\n\r\nhello");

        assert_eq!(output.status, 201);
        assert_eq!(
            output.headers,
            vec![("Content-Type".to_string(), "text/plain".to_string())]
        );
        assert_eq!(output.body, b"hello");
    }

    #[test]
    fn defaults_to_html_when_headers_are_missing() {
        let output = decode_output(b"hello");

        assert_eq!(output.status, 200);
        assert_eq!(
            output.headers,
            vec![("Content-Type".to_string(), "text/html".to_string())]
        );
        assert_eq!(output.body, b"hello");
    }

    #[test]
    fn runs_configured_cgi_script() {
        let request = Request {
            method: HttpMethod::Post,
            path: "/cgi".to_string(),
            query: "submit=1".to_string(),
            version: "HTTP/1.1".to_string(),
            headers: HashMap::from([
                ("Host".to_string(), " 127.0.0.1:8080".to_string()),
                (
                    "Content-Type".to_string(),
                    " application/x-www-form-urlencoded".to_string(),
                ),
            ]),
            data: Data {
                body: b"hello=world".to_vec(),
                query_params: HashMap::new(),
                cookies: HashMap::new(),
                session_id: None,
            },
        };

        let response = handler(CgiConfig {
            script_path: "./www/cgi/index.py".to_string(),
            cgi_interpreter: "/usr/bin/python3".to_string(),
        })(&request);

        assert_eq!(response.status, StatusCode::Ok);
        assert_eq!(
            response.headers.get("Content-Type"),
            Some(&"text/plain".to_string())
        );
        assert_eq!(
            String::from_utf8(response.body).unwrap(),
            "method=POST\nquery=submit=1\nbody=hello=world\n"
        );
    }

    #[test]
    fn runs_configured_bash_cgi_script() {
        let request = Request {
            method: HttpMethod::Post,
            path: "/cgi".to_string(),
            query: "shell=1".to_string(),
            version: "HTTP/1.1".to_string(),
            headers: HashMap::from([("Host".to_string(), " 127.0.0.1:8080".to_string())]),
            data: Data {
                body: b"from=bash".to_vec(),
                query_params: HashMap::new(),
                cookies: HashMap::new(),
                session_id: None,
            },
        };

        let response = handler(CgiConfig {
            script_path: "./www/cgi/bash-test.sh".to_string(),
            cgi_interpreter: "/bin/bash".to_string(),
        })(&request);

        assert_eq!(response.status, StatusCode::Ok);
        assert_eq!(
            response.headers.get("Content-Type"),
            Some(&"text/plain".to_string())
        );
        assert_eq!(
            String::from_utf8(response.body).unwrap(),
            "bash_method=POST\nbash_query=shell=1\nbash_body=from=bash\n"
        );
    }
}
