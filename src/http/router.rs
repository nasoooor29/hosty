use std::{
    collections::HashMap,
    io,
    net::Ipv4Addr,
    os::fd::RawFd,
    time::{Duration, Instant},
};

use libc::{EPOLLERR, EPOLLHUP, EPOLLIN, EPOLLOUT, EPOLLRDHUP};

use crate::{
    error,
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
    pub pages: HashMap<StatusCode, &'static [u8]>,
    pub listen_fd: i32,
    pub conns: HashMap<RawFd, Conn>,
    request_timeout: Duration,
    body_size_limit: usize,
    pub session_vault: SessionVault,
    pub port: u16,
    epfd: RawFd,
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
        let listen_fd = create_listen_socket(port, Ipv4Addr::UNSPECIFIED)?;
        let mask = (EPOLLIN | EPOLLERR | EPOLLHUP) as u32;
        epoll_add(epfd, listen_fd, mask)?;

        return Ok(Self {
            epfd,
            request_timeout: timeout,
            body_size_limit,
            session_vault: SessionVault::default(),

            routes: HashMap::new(),
            pages: HashMap::new(),
            listen_fd,
            conns: HashMap::new(),
            port,
        });
    }
    // we will add it similar to the go 1.22 style `GET /path`
    pub fn add_route<F>(&mut self, meth_path: &str, handler: F)
    where
        F: Fn(&Request) -> Response + Send + Sync + 'static,
    {
        self.routes.insert(meth_path.to_string(), Box::new(handler));
    }

    fn error_response_from_pages(
        pages: &HashMap<StatusCode, &'static [u8]>,
        status: StatusCode,
    ) -> Response {
        match pages.get(&status).or_else(|| DEFAULT_PAGES.get(&status)) {
            Some(body) => Response::new(status, "text/html; charset=utf-8", body.to_vec()),
            None => Response::error_response(status),
        }
    }

    pub fn handle(&mut self, req: &mut Request) -> Response {
        let session = self.session_vault.get_or_create(&req.data.cookies);
        req.data.session_id = Some(session.id.clone());

        let mut response = self.route_response(req);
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

    fn route_response(&self, req: &Request) -> Response {
        let meth_path = format!("{} {}", req.method.to_string(), req.path);
        match self.routes.get(&meth_path) {
            Some(handler) => handler(req),

            None => {
                if let Some((_, handler)) = self
                    .routes
                    .iter()
                    .filter(|(route, _)| {
                        route_matches_prefix(route, req.method.to_string(), &req.path)
                    })
                    .max_by_key(|(route, _)| route.len())
                {
                    return handler(req);
                }

                for route in self.routes.keys() {
                    let parts: Vec<&str> = route.split_whitespace().collect();

                    if parts.len() == 2 && route_path_matches(parts[1], &req.path) {
                        return Self::error_response_from_pages(
                            &self.pages,
                            StatusCode::MethodNotAllowed,
                        );
                    }
                }

                Self::error_response_from_pages(&self.pages, StatusCode::NotFound)
            }
        }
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
