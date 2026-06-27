use std::{collections::HashMap, mem, os::fd::RawFd};

use libc::{EPOLLIN, epoll_event};

use crate::{
    epoll_add,
    http::models::{HttpMethod, Request, Response},
    utils::helpers::{create_epoll, create_listen_socket},
};

pub type Handler = fn(&Request) -> Response;

pub struct Router {
    routes: HashMap<String, Handler>,
    listen_fd: i32,
    conns: HashMap<RawFd, Conn>,
    events: Vec<epoll_event>,
    // listen_fd_to_port: HashMap<RawFd, u16>,
    port: u16,
}

#[derive(Debug)]
pub struct Conn {
    local_port: u16,
    in_buf: Vec<u8>,
    out_buf: Vec<u8>,
    state: ConnState,
}

#[derive(Debug)]
enum ConnState {
    ReadingHeaders,
    Responding,
}
impl Router {
    pub fn new(port: u16) -> Self {
        // let epfd = create_epoll().unwrap();
        let listen_fd = create_listen_socket(port).unwrap();
        return Self {
            routes: HashMap::new(),
            listen_fd,
            conns: HashMap::new(),
            events: vec![unsafe { mem::zeroed() }; 128],
            port,
        };
    }
    // we will add it similar to the go 1.22 style `GET /path`
    pub fn add_route(&mut self, meth_path: &str, handler: Handler) {
        self.routes.insert(meth_path.to_string(), handler);
    }
    pub fn handle(&self, req: &Request) -> Response {
        let meth_path = format!("{} {}", req.method.to_string(), req.path);
        match self.routes.get(&meth_path) {
            Some(handler) => handler(req),
            None => Response::new_not_found(),
        }
    }
}
