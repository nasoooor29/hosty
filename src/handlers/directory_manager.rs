use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use serde::Deserialize;

use crate::http::{models::StatusCode, request::Request, response::Response, router::Handler};

#[derive(Debug, Clone, Deserialize)]
pub struct DirectoryManagerConfig {
    pub path: String,
    pub root: String,
    #[serde(default)]
    pub index: Option<String>,
    pub directory_listing: bool,
}

pub fn handler(config: DirectoryManagerConfig) -> Handler {
    let mount_path = normalize_mount_path(&config.path);
    let root = PathBuf::from(config.root);
    let index = config.index;
    let directory_listing = config.directory_listing;

    Box::new(move |request| {
        let Some(target) = target_path(&root, &mount_path, &request.path) else {
            return Response::error_response(StatusCode::Forbidden);
        };

        match request.method.to_string() {
            "GET" => handle_get(&target, index.as_deref(), directory_listing),
            "POST" => handle_post(request, &target),
            "DELETE" => handle_delete(&target),
            _ => Response::error_response(StatusCode::MethodNotAllowed),
        }
    })
}

fn handle_get(target: &Path, index: Option<&str>, directory_listing: bool) -> Response {
    if target.is_file() {
        return match fs::read(target) {
            Ok(body) => Response::new(StatusCode::Ok, content_type(target), body),
            Err(_) => Response::error_response(StatusCode::InternalServerError),
        };
    }

    if target.is_dir() {
        if let Some(index) = index {
            let index_target = target.join(index);
            if index_target.is_file() {
                return match fs::read(&index_target) {
                    Ok(body) => Response::new(StatusCode::Ok, content_type(&index_target), body),
                    Err(_) => Response::error_response(StatusCode::InternalServerError),
                };
            }
        }

        if !directory_listing {
            return Response::error_response(StatusCode::Forbidden);
        }

        return match list_directory(target) {
            Ok(body) => Response::new(StatusCode::Ok, "text/html; charset=utf-8", body),
            Err(_) => Response::error_response(StatusCode::InternalServerError),
        };
    }

    Response::error_response(StatusCode::NotFound)
}

fn handle_post(request: &Request, target: &Path) -> Response {
    let mut write_target = target.to_path_buf();

    if target.is_dir() {
        let Some(filename) = upload_filename(request) else {
            return Response::text_response(
                StatusCode::BadRequest,
                "POST to a directory requires X-Filename header or filename query parameter",
            );
        };

        if !is_safe_filename(&filename) {
            return Response::error_response(StatusCode::Forbidden);
        }

        write_target.push(filename);
    }

    if request.data.body.is_empty() && request.path.ends_with('/') {
        return match fs::create_dir_all(&write_target) {
            Ok(_) => Response::text_response(StatusCode::Created, "directory created"),
            Err(_) => Response::error_response(StatusCode::InternalServerError),
        };
    }

    if let Some(parent) = write_target.parent() {
        if fs::create_dir_all(parent).is_err() {
            return Response::error_response(StatusCode::InternalServerError);
        }
    }

    let existed = write_target.exists();
    match fs::write(&write_target, &request.data.body) {
        Ok(_) if existed => Response::text_response(StatusCode::Ok, "file written"),
        Ok(_) => Response::text_response(StatusCode::Created, "file created"),
        Err(_) => Response::error_response(StatusCode::InternalServerError),
    }
}

fn handle_delete(target: &Path) -> Response {
    if target.is_file() {
        return match fs::remove_file(target) {
            Ok(_) => Response::text_response(StatusCode::Ok, "file deleted"),
            Err(_) => Response::error_response(StatusCode::InternalServerError),
        };
    }

    if target.is_dir() {
        return match fs::remove_dir(target) {
            Ok(_) => Response::text_response(StatusCode::Ok, "directory deleted"),
            Err(err) if err.kind() == std::io::ErrorKind::DirectoryNotEmpty => {
                Response::text_response(StatusCode::BadRequest, "directory is not empty")
            }
            Err(_) => Response::error_response(StatusCode::InternalServerError),
        };
    }

    Response::error_response(StatusCode::NotFound)
}

fn target_path(root: &Path, mount_path: &str, request_path: &str) -> Option<PathBuf> {
    if !path_matches_prefix(request_path, mount_path) {
        return None;
    }

    let suffix = request_path
        .strip_prefix(mount_path)
        .unwrap_or("")
        .trim_start_matches('/');
    let mut target = root.to_path_buf();

    for component in Path::new(suffix).components() {
        match component {
            Component::Normal(part) => target.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }

    Some(target)
}

fn list_directory(target: &Path) -> std::io::Result<Vec<u8>> {
    let mut entries = fs::read_dir(target)?
        .filter_map(Result::ok)
        .map(|entry| {
            let is_dir = entry
                .file_type()
                .map(|file_type| file_type.is_dir())
                .unwrap_or(false);
            let mut name = entry.file_name().to_string_lossy().into_owned();
            if is_dir {
                name.push('/');
            }
            name
        })
        .collect::<Vec<_>>();

    entries.sort();

    let mut body = String::from("<!doctype html><html><body><h1>Index of directory</h1><ul>");
    for entry in entries {
        body.push_str("<li>");
        body.push_str(&html_escape(&entry));
        body.push_str("</li>");
    }
    body.push_str("</ul></body></html>");

    Ok(body.into_bytes())
}

fn upload_filename(request: &Request) -> Option<String> {
    request
        .headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("X-Filename"))
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| request.data.query_params.get("filename").cloned())
}

fn is_safe_filename(filename: &str) -> bool {
    !filename.is_empty()
        && Path::new(filename)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}

fn normalize_mount_path(path: &str) -> String {
    let path = if path.starts_with('/') {
        path.to_string()
    } else {
        format!("/{path}")
    };

    path.trim_end_matches('/').to_string()
}

fn path_matches_prefix(path: &str, prefix: &str) -> bool {
    path == prefix || path.starts_with(&format!("{prefix}/"))
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "application/javascript; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("txt") => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::*;
    use crate::http::{
        models::HttpMethod,
        request::{Data, Request},
    };

    #[test]
    fn serves_files_under_root() {
        let root = temp_root();
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("hello.txt"), b"hello").unwrap();
        let handler = handler(DirectoryManagerConfig {
            path: "/uploads".to_string(),
            root: root.to_string_lossy().into_owned(),
            index: None,
            directory_listing: true,
        });

        let response = handler(&request(HttpMethod::Get, "/uploads/hello.txt", Vec::new()));

        assert_eq!(response.status, StatusCode::Ok);
        assert_eq!(response.body, b"hello");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rejects_path_traversal() {
        let root = temp_root();
        let handler = handler(DirectoryManagerConfig {
            path: "/uploads".to_string(),
            root: root.to_string_lossy().into_owned(),
            index: None,
            directory_listing: true,
        });

        let response = handler(&request(HttpMethod::Get, "/uploads/../secret", Vec::new()));

        assert_eq!(response.status, StatusCode::Forbidden);
    }

    #[test]
    fn writes_and_deletes_files() {
        let root = temp_root();
        let handler = handler(DirectoryManagerConfig {
            path: "/uploads".to_string(),
            root: root.to_string_lossy().into_owned(),
            index: None,
            directory_listing: true,
        });

        let write = handler(&request(
            HttpMethod::Post,
            "/uploads/new.txt",
            b"body".to_vec(),
        ));
        let delete = handler(&request(HttpMethod::Delete, "/uploads/new.txt", Vec::new()));

        assert_eq!(write.status, StatusCode::Created);
        assert_eq!(delete.status, StatusCode::Ok);
        assert!(!root.join("new.txt").exists());
        fs::remove_dir_all(root).unwrap();
    }

    fn request(method: HttpMethod, path: &str, body: Vec<u8>) -> Request {
        Request {
            method,
            path: path.to_string(),
            version: "HTTP/1.1".to_string(),
            headers: HashMap::new(),
            query: "".to_string(),
            data: Data {
                body,
                query_params: HashMap::new(),
                cookies: HashMap::new(),
                session_id: None,
            },
        }
    }

    fn temp_root() -> PathBuf {
        std::env::temp_dir().join(format!(
            "hosty-directory-manager-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }
}
