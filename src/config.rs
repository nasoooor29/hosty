use std::{collections::HashMap, fs, io, path::Path};

use serde::Deserialize;

use crate::http::models::StatusCode;

#[derive(Debug, Clone, Deserialize)]
pub struct ServerConfig {
    pub listen: u16,
    #[serde(default = "default_server_name")]
    pub server_name: String,
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_client_max_body_size")]
    pub client_max_body_size: String,
    #[serde(default)]
    pub error_page: HashMap<String, String>,
    #[serde(default)]
    pub routes: Vec<RouteConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RouteConfig {
    Static {
        path: String,
        #[serde(default = "default_methods")]
        methods: Vec<String>,
        root: String,
        #[serde(default)]
        index: Option<String>,
        #[serde(default)]
        directory_listing: bool,
    },
    Redirect {
        path: String,
        #[serde(default = "default_get")]
        methods: Vec<String>,
        status_code: u16,
        target: String,
    },
    Cgi {
        path: String,
        #[serde(default = "default_methods")]
        methods: Vec<String>,
        script_path: String,
        cgi_interpreter: String,
    },
}

impl ServerConfig {
    pub fn body_size_limit(&self) -> io::Result<usize> {
        parse_size(&self.client_max_body_size)
    }

    pub fn load_error_pages(&self) -> io::Result<HashMap<StatusCode, Vec<u8>>> {
        let mut pages = HashMap::new();

        for (code, path) in &self.error_page {
            let status = code
                .parse::<u16>()
                .ok()
                .and_then(StatusCode::from_u16)
                .ok_or_else(|| invalid_config(format!("unsupported error_page status {code}")))?;
            let body = fs::read(path).map_err(|err| {
                invalid_config(format!(
                    "failed to read error_page {code} from {path}: {err}"
                ))
            })?;
            pages.insert(status, body);
        }

        Ok(pages)
    }
}

pub fn load_config_file(path: impl AsRef<Path>) -> io::Result<Vec<ServerConfig>> {
    let path = path.as_ref();
    let raw = fs::read_to_string(path).map_err(|err| {
        invalid_config(format!(
            "failed to read config file {}: {err}",
            path.display()
        ))
    })?;

    serde_json::from_str(&raw).map_err(|err| {
        invalid_config(format!(
            "failed to parse config file {} as JSON: {err}",
            path.display()
        ))
    })
}

pub fn validate_unique_ports(configs: &[ServerConfig]) -> io::Result<()> {
    let mut ports = HashMap::new();

    for config in configs {
        if let Some(existing_name) = ports.insert(config.listen, config.server_name.as_str()) {
            return Err(invalid_config(format!(
                "listen port {} is already used by server_name {}; cannot also use it for {}",
                config.listen, existing_name, config.server_name
            )));
        }
    }

    Ok(())
}

fn parse_size(value: &str) -> io::Result<usize> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(invalid_config("client_max_body_size cannot be empty"));
    }

    let (number, multiplier) = match trimmed.as_bytes().last().copied() {
        Some(b'K') | Some(b'k') => (&trimmed[..trimmed.len() - 1], 1024usize),
        Some(b'M') | Some(b'm') => (&trimmed[..trimmed.len() - 1], 1024usize * 1024),
        Some(b'G') | Some(b'g') => (&trimmed[..trimmed.len() - 1], 1024usize * 1024 * 1024),
        _ => (trimmed, 1),
    };

    let number = number
        .trim()
        .parse::<usize>()
        .map_err(|_| invalid_config(format!("invalid client_max_body_size {value}")))?;

    number
        .checked_mul(multiplier)
        .ok_or_else(|| invalid_config(format!("client_max_body_size {value} is too large")))
}

fn invalid_config(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

fn default_server_name() -> String {
    "localhost".to_string()
}

fn default_host() -> String {
    "0.0.0.0".to_string()
}

fn default_client_max_body_size() -> String {
    "1K".to_string()
}

fn default_methods() -> Vec<String> {
    vec!["GET".to_string(), "POST".to_string()]
}

fn default_get() -> Vec<String> {
    vec!["GET".to_string()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_size_suffixes() {
        assert_eq!(parse_size("10M").unwrap(), 10 * 1024 * 1024);
        assert_eq!(parse_size("5K").unwrap(), 5 * 1024);
        assert_eq!(parse_size("42").unwrap(), 42);
    }

    #[test]
    fn rejects_duplicate_listen_ports() {
        let configs = vec![
            minimal_server("a.local", 8080),
            minimal_server("b.local", 8080),
        ];

        let err = validate_unique_ports(&configs).unwrap_err();

        assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        assert!(err.to_string().contains("listen port 8080 is already used"));
    }

    fn minimal_server(server_name: &str, listen: u16) -> ServerConfig {
        ServerConfig {
            listen,
            server_name: server_name.to_string(),
            host: "127.0.0.1".to_string(),
            client_max_body_size: "1K".to_string(),
            error_page: HashMap::new(),
            routes: Vec::new(),
        }
    }
}
