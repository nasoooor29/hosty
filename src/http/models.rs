use std::collections::HashMap;

use serde::Deserialize;

#[derive(Debug, Clone, Copy)]
pub enum StatusCode {
    Ok,
    Created,
    NoContent,
    BadRequest,
    // Forbidden,
    NotFound,
    MethodNotAllowed,
    // PayloadTooLarge,
    InternalServerError,
    VersionNotSupported,
}

impl StatusCode {
    pub fn code(self) -> u16 {
        match self {
            StatusCode::Ok => 200,
            StatusCode::BadRequest => 400,
            StatusCode::Created => 201,
            StatusCode::NoContent => 204,
            // StatusCode::Forbidden => 403,
            StatusCode::NotFound => 404,
            StatusCode::MethodNotAllowed => 405,
            // StatusCode::PayloadTooLarge => 413,
            StatusCode::InternalServerError => 500,
            StatusCode::VersionNotSupported => 505,
        }
    }

    pub fn reason(self) -> String {
        match self {
            StatusCode::Ok => "OK",
            StatusCode::BadRequest => "Bad Request",
            // StatusCode::Forbidden => "Forbidden",
            StatusCode::Created => "Created",
            StatusCode::NoContent => "No Content",
            StatusCode::NotFound => "Not Found",
            StatusCode::MethodNotAllowed => "Method Not Allowed",
            // StatusCode::PayloadTooLarge => "Payload Too Large",
            StatusCode::InternalServerError => "Internal Server Error",
            StatusCode::VersionNotSupported => "HTTP Version Not Supported",
        }
        .to_string()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub enum HttpMethod {
    Get,
    Post,
    Delete,
    Unknown(String),
}

impl HttpMethod {
    pub fn from_str(s: &str) -> Self {
        match s {
            "GET" => HttpMethod::Get,
            "POST" => HttpMethod::Post,
            "DELETE" => HttpMethod::Delete,
            other => HttpMethod::Unknown(other.to_string()),
        }
    }
    pub fn list() -> Vec<HttpMethod> {
        vec![HttpMethod::Get, HttpMethod::Post, HttpMethod::Delete]
    }
    pub fn to_string(&self) -> &str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Delete => "DELETE",
            HttpMethod::Unknown(s) => s.as_str(),
        }
    }
}
