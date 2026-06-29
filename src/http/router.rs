use std::{
    collections::HashMap,
    io,
    net::{Ipv4Addr, SocketAddr, ToSocketAddrs},
    os::fd::RawFd,
    time::{Duration, Instant},
};

use libc::{EPOLLERR, EPOLLHUP, EPOLLIN, EPOLLOUT, EPOLLRDHUP};

use crate::{
    config::{RouteConfig, ServerConfig},
    error,
    handlers::{
        cgi::{CgiConfig, handler as cgi_handler},
        directory_manager::{DirectoryManagerConfig, handler as directory_manager_handler},
        redirect::{RedirectConfig, handler as redirect_handler},
    },
    http::{
        models::StatusCode,
        request::Request,
        response::Response,
        session::{SESSION_COOKIE_NAME, SessionVault},
    },
    info,
    utils::{
        helpers::{
            accept_nonblocking, close_fd, create_listen_socket, epoll_add, epoll_del, epoll_mod,
            recv_nonblocking, send_nonblocking,
        },
        pages::DEFAULT_PAGES,
    },
};

pub type Handler = Box<dyn Fn(&Request) -> Response + Send + Sync + 'static>;

pub struct Router {
    pub routes: HashMap<String, Handler>,
    pub pages: HashMap<StatusCode, Vec<u8>>,
    pub server_name: String,
    pub host: String,
    pub virtual_hosts: HashMap<String, VirtualHost>,
    pub listen_fd: i32,
    pub conns: HashMap<RawFd, Conn>,
    request_timeout: Duration,
    body_size_limit: usize,
    pub session_vault: SessionVault,
    pub port: u16,
    epfd: RawFd,
}

pub struct VirtualHost {
    pub routes: HashMap<String, Handler>,
    pages: HashMap<StatusCode, Vec<u8>>,
    session_vault: SessionVault,
}

#[derive(Debug)]
pub struct Conn {
    in_buf: Vec<u8>,
    out_buf: Vec<u8>,
    state: ConnState,
    request_deadline: Instant,
}

#[derive(Debug)]
enum ConnState {
    ReadingHeaders,
    Responding,
}
impl Router {
    pub fn new(
        port: u16,
        epfd: RawFd,
        timeout: Duration,
        body_size_limit: usize,
    ) -> io::Result<Self> {
        Self::new_with_host(port, Ipv4Addr::UNSPECIFIED, epfd, timeout, body_size_limit)
    }

    fn new_with_host(
        port: u16,
        host: Ipv4Addr,
        epfd: RawFd,
        timeout: Duration,
        body_size_limit: usize,
    ) -> io::Result<Self> {
        let listen_fd = create_listen_socket(port, host)?;
        let mask = (EPOLLIN | EPOLLERR | EPOLLHUP) as u32;
        epoll_add(epfd, listen_fd, mask)?;

        return Ok(Self {
            epfd,
            request_timeout: timeout,
            body_size_limit,
            session_vault: SessionVault::default(),

            routes: HashMap::new(),
            pages: HashMap::new(),
            server_name: "localhost".to_string(),
            host: host.to_string(),
            virtual_hosts: HashMap::new(),
            listen_fd,
            conns: HashMap::new(),
            port,
        });
    }

    pub fn from_config(config: ServerConfig, epfd: RawFd, timeout: Duration) -> io::Result<Self> {
        let body_size_limit = config.body_size_limit()?;
        let pages = config.load_error_pages()?;
        let bind_host = resolve_ipv4(&config.host, config.listen)?;
        let mut router =
            Self::new_with_host(config.listen, bind_host, epfd, timeout, body_size_limit)?;

        router.pages = pages;
        router.server_name = config.server_name;
        router.host = config.host;
        for route in config.routes {
            router.add_config_route(route)?;
        }

        Ok(router)
    }

    pub fn add_virtual_host(&mut self, config: ServerConfig) -> io::Result<()> {
        let body_size_limit = config.body_size_limit()?;
        self.body_size_limit = self.body_size_limit.max(body_size_limit);

        let pages = config.load_error_pages()?;
        let server_name = config.server_name;
        let mut virtual_host = VirtualHost {
            routes: HashMap::new(),
            pages,
            session_vault: SessionVault::default(),
        };

        for route in config.routes {
            Self::add_config_route_to(&mut virtual_host.routes, route)?;
        }

        self.virtual_hosts.insert(server_name, virtual_host);
        Ok(())
    }

    pub fn server_names(&self) -> Vec<String> {
        let mut names = vec![self.server_name.clone()];
        names.extend(self.virtual_hosts.keys().cloned());
        names
    }

    pub fn route_count(&self) -> usize {
        self.routes.len()
            + self
                .virtual_hosts
                .values()
                .map(|virtual_host| virtual_host.routes.len())
                .sum::<usize>()
    }

    fn add_config_route(&mut self, route: RouteConfig) -> io::Result<()> {
        Self::add_config_route_to(&mut self.routes, route)
    }

    fn add_config_route_to(
        routes: &mut HashMap<String, Handler>,
        route: RouteConfig,
    ) -> io::Result<()> {
        match route {
            RouteConfig::Static {
                path,
                methods,
                root,
                index,
                directory_listing,
            } => {
                let config = DirectoryManagerConfig {
                    path: path.clone(),
                    root,
                    index,
                    directory_listing,
                };
                for method in methods {
                    routes.insert(
                        format!("{} {}", method, route_key_path(&path)),
                        directory_manager_handler(config.clone()),
                    );
                }
            }
            RouteConfig::Redirect {
                path,
                methods,
                status_code,
                target,
            } => {
                let config = RedirectConfig {
                    status_code,
                    target,
                };
                for method in methods {
                    routes.insert(
                        format!("{} {}", method, path),
                        redirect_handler(config.clone()),
                    );
                }
            }
            RouteConfig::Cgi {
                path,
                methods,
                script_path,
                cgi_interpreter,
            } => {
                let config = CgiConfig {
                    script_path,
                    cgi_interpreter,
                };
                for method in methods {
                    routes.insert(format!("{} {}", method, path), cgi_handler(config.clone()));
                }
            }
        }

        Ok(())
    }
    // we will add it similar to the go 1.22 style `GET /path`
    #[allow(dead_code)]
    pub fn add_route<F>(&mut self, meth_path: &str, handler: F)
    where
        F: Fn(&Request) -> Response + Send + Sync + 'static,
    {
        self.routes.insert(meth_path.to_string(), Box::new(handler));
    }

    fn error_response_from_pages(
        pages: &HashMap<StatusCode, Vec<u8>>,
        status: StatusCode,
    ) -> Response {
        match pages.get(&status).or_else(|| DEFAULT_PAGES.get(&status)) {
            Some(body) => Response::new(status, "text/html; charset=utf-8", body.to_vec()),
            None => Response::error_response(status),
        }
    }

    pub fn handle(&mut self, req: &mut Request) -> Response {
        let requested_host = request_server_name(req);
        if let Some(virtual_host) = requested_host
            .as_deref()
            .and_then(|host| self.virtual_hosts.get_mut(host))
        {
            return Self::handle_with_host(req, virtual_host);
        }

        self.handle_default(req)
    }

    fn handle_default(&mut self, req: &mut Request) -> Response {
        let session = self.session_vault.get_or_create(&req.data.cookies);
        req.data.session_id = Some(session.id.clone());

        let mut response = Self::route_response_with(&self.routes, &self.pages, req);
        Self::apply_custom_error_page_with(&self.pages, &mut response);
        if session.created {
            let max_age = self.session_vault.ttl.as_secs().to_string();
            response.add_cookie(
                SESSION_COOKIE_NAME,
                &session.id,
                &[
                    ("Path", "/"),
                    ("Max-Age", max_age.as_str()),
                    ("HttpOnly", ""),
                    ("SameSite", "Lax"),
                ],
            );
        }

        info!("request", "method" => req.method.to_string(), "path" => req.path.clone(), "status" => response.status.to_string(), "session_id" => session.id.clone());
        response
    }

    fn handle_with_host(req: &mut Request, virtual_host: &mut VirtualHost) -> Response {
        let session = virtual_host.session_vault.get_or_create(&req.data.cookies);
        req.data.session_id = Some(session.id.clone());

        let mut response =
            Self::route_response_with(&virtual_host.routes, &virtual_host.pages, req);
        Self::apply_custom_error_page_with(&virtual_host.pages, &mut response);
        if session.created {
            let max_age = virtual_host.session_vault.ttl.as_secs().to_string();
            response.add_cookie(
                SESSION_COOKIE_NAME,
                &session.id,
                &[
                    ("Path", "/"),
                    ("Max-Age", max_age.as_str()),
                    ("HttpOnly", ""),
                    ("SameSite", "Lax"),
                ],
            );
        }

        info!("request", "method" => req.method.to_string(), "path" => req.path.clone(), "status" => response.status.to_string(), "session_id" => session.id.clone());
        response
    }

    fn route_response_with(
        routes: &HashMap<String, Handler>,
        pages: &HashMap<StatusCode, Vec<u8>>,
        req: &Request,
    ) -> Response {
        let meth_path = format!("{} {}", req.method.to_string(), req.path);
        match routes.get(&meth_path) {
            Some(handler) => handler(req),

            None => {
                if let Some((_, handler)) = routes
                    .iter()
                    .filter(|(route, _)| {
                        route_matches_prefix(route, req.method.to_string(), &req.path)
                    })
                    .max_by_key(|(route, _)| route.len())
                {
                    return handler(req);
                }

                for route in routes.keys() {
                    let parts: Vec<&str> = route.split_whitespace().collect();

                    if parts.len() == 2 && route_path_matches(parts[1], &req.path) {
                        return Self::error_response_from_pages(
                            pages,
                            StatusCode::MethodNotAllowed,
                        );
                    }
                }

                Self::error_response_from_pages(pages, StatusCode::NotFound)
            }
        }
    }

    fn apply_custom_error_page_with(pages: &HashMap<StatusCode, Vec<u8>>, response: &mut Response) {
        if response.status.code() < 400 {
            return;
        }

        let Some(body) = pages.get(&response.status) else {
            return;
        };

        response.body = body.clone();
        response.headers.insert(
            "Content-Type".to_string(),
            "text/html; charset=utf-8".to_string(),
        );
        response.headers.insert(
            "Content-Length".to_string(),
            response.body.len().to_string(),
        );
    }

    pub fn handle_listen(self: &mut Self) -> Result<(), std::io::Error> {
        loop {
            match accept_nonblocking(self.listen_fd) {
                Ok(Some(client_fd)) => {
                    self.conns.insert(
                        client_fd,
                        Conn {
                            in_buf: Vec::new(),
                            out_buf: Vec::new(),
                            state: ConnState::ReadingHeaders,
                            request_deadline: Instant::now() + self.request_timeout,
                        },
                    );

                    let mask = (EPOLLIN | EPOLLRDHUP | EPOLLERR | EPOLLHUP) as u32;
                    epoll_add(self.epfd, client_fd, mask)?;
                }
                Ok(None) => break,
                Err(e) => {
                    error!("accept error", "error" => e);
                    break;
                }
            }
        }

        Ok(())
    }

    pub fn handle_client_readable(&mut self, fd: RawFd) -> io::Result<()> {
        let mut buf = [0u8; 4096];

        loop {
            match recv_nonblocking(fd, &mut buf)? {
                Some(0) => {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "peer closed"));
                }
                Some(nread) => {
                    let c = self
                        .conns
                        .get_mut(&fd)
                        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "conn missing"))?;

                    c.in_buf.extend_from_slice(&buf[..nread]);

                    if !matches!(c.state, ConnState::ReadingHeaders) {
                        return Ok(());
                    }

                    let complete_len = match Request::complete_len(&c.in_buf, self.body_size_limit)
                    {
                        Ok(Some(complete_len)) => complete_len,
                        Ok(None) => return Ok(()),
                        Err(status) => {
                            let response = Self::error_response_from_pages(&self.pages, status);
                            c.out_buf.extend_from_slice(&response.to_bytes());
                            c.state = ConnState::Responding;

                            let mask =
                                (EPOLLIN | EPOLLOUT | EPOLLRDHUP | EPOLLERR | EPOLLHUP) as u32;
                            epoll_mod(self.epfd, fd, mask)?;
                            return Ok(());
                        }
                    };

                    let req_bytes = c.in_buf[..complete_len].to_vec();

                    let response = match Request::from_bytes(&req_bytes) {
                        Ok(req) => {
                            // info!("request {} {}", req.method.to_string(), req.path);
                            let mut req = req;
                            self.handle(&mut req)
                        }
                        Err(status) => Self::error_response_from_pages(&self.pages, status),
                    };

                    let c = self
                        .conns
                        .get_mut(&fd)
                        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "conn missing"))?;

                    c.out_buf.extend_from_slice(&response.to_bytes());
                    c.state = ConnState::Responding;

                    let mask = (EPOLLIN | EPOLLOUT | EPOLLRDHUP | EPOLLERR | EPOLLHUP) as u32;
                    epoll_mod(self.epfd, fd, mask)?;
                }
                None => break,
            }
        }

        Ok(())
    }

    pub fn handle_client_writable(&mut self, fd: RawFd) -> io::Result<()> {
        let mut should_close = false;

        {
            let c = self
                .conns
                .get_mut(&fd)
                .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "conn missing"))?;

            while !c.out_buf.is_empty() {
                match send_nonblocking(fd, &c.out_buf)? {
                    Some(nsent) => {
                        c.out_buf.drain(..nsent);
                    }
                    None => break,
                }
            }

            if matches!(c.state, ConnState::Responding) && c.out_buf.is_empty() {
                should_close = true;
            }
        }

        if should_close {
            self.drop_conn(fd)?;
        }

        Ok(())
    }

    pub fn drop_timed_out_requests(&mut self) -> io::Result<()> {
        let now = Instant::now();
        let timed_out_fds: Vec<RawFd> = self
            .conns
            .iter()
            .filter_map(|(&fd, conn)| {
                if matches!(conn.state, ConnState::ReadingHeaders) && now >= conn.request_deadline {
                    Some(fd)
                } else {
                    None
                }
            })
            .collect();

        for fd in timed_out_fds {
            info!("request timeout", "fd" => fd);
            self.drop_conn(fd)?;
        }

        Ok(())
    }

    pub fn drop_conn(&mut self, fd: i32) -> Result<(), std::io::Error> {
        epoll_del(self.epfd, fd)?;
        self.conns.remove(&fd);
        close_fd(fd)?;
        Ok(())
    }
}

fn route_matches_prefix(route: &str, method: &str, path: &str) -> bool {
    let parts: Vec<&str> = route.split_whitespace().collect();
    parts.len() == 2 && parts[0] == method && route_path_matches(parts[1], path)
}

fn route_path_matches(route_path: &str, path: &str) -> bool {
    if !route_path.ends_with('/') {
        return route_path == path;
    }

    let dir_path = route_path.trim_end_matches('/');
    path == dir_path || path.starts_with(route_path)
}

fn route_key_path(path: &str) -> String {
    if path == "/" || path.ends_with('/') {
        path.to_string()
    } else {
        format!("{path}/")
    }
}

fn request_server_name(req: &Request) -> Option<String> {
    let host = req
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("Host"))?
        .1
        .trim();

    if let Some(host) = host
        .strip_prefix('[')
        .and_then(|host| host.split(']').next())
    {
        return Some(host.to_string());
    }

    Some(host.split(':').next().unwrap_or(host).to_string())
}

fn resolve_ipv4(host: &str, port: u16) -> io::Result<Ipv4Addr> {
    if let Ok(addr) = host.parse::<Ipv4Addr>() {
        return Ok(addr);
    }

    (host, port)
        .to_socket_addrs()?
        .find_map(|addr| match addr {
            SocketAddr::V4(addr) => Some(*addr.ip()),
            SocketAddr::V6(_) => None,
        })
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("could not resolve host {host}"),
            )
        })
}
