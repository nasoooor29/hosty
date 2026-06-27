use std::{collections::HashMap, mem, os::fd::RawFd};

use libc::EPOLLIN;

use crate::{
    error,
    http::router::Router,
    info,
    utils::helpers::{create_epoll, epoll_wait_blocking, should_drop},
};

// the server can have many routers inside it
// each router will have listen to one port
// each router will have many routes inside it
pub struct Server {
    pub epfd: i32,
    routers: HashMap<RawFd, Router>,
    events: Vec<libc::epoll_event>,
}
impl Server {
    pub fn new() -> Result<Self, std::io::Error> {
        let ep_fd = create_epoll()?;
        Ok(Server {
            events: vec![unsafe { mem::zeroed() }; 128],
            epfd: ep_fd,
            routers: HashMap::new(),
        })
    }
    pub fn new_router(&mut self, port: u16) -> Result<Router, std::io::Error> {
        let router = Router::new(port, self.epfd);
        Ok(router)
    }

    pub fn add_router(&mut self, router: Router) {
        self.routers.insert(router.listen_fd, router);
    }
    pub fn listen_and_serve(&mut self) -> Result<(), std::io::Error> {
        let n = epoll_wait_blocking(self.epfd, &mut self.events)?;
        for i in 0..n {
            let (fd, flags) = {
                let event = &self.events[i];
                (event.u64 as RawFd, event.events)
            };
            // find the router that has this fd as listen_fd
            let router = self.routers.get_mut(&fd).expect("Router not found for fd");
            router.handle_listen()?;

            if should_drop(flags) {
                router.drop_conn(fd)?;
                continue;
            }
            if (flags & EPOLLIN as u32) == 0 {
                continue;
            }

            if let Err(e) = router.handle_client_readable(fd) {
                error!("read error fd={fd}: {e}");
                router.drop_conn(fd)?;
                continue;
            }
            if let Err(e) = router.handle_client_writable(fd) {
                error!("write error fd={fd}: {e}");
                router.drop_conn(fd)?;
                continue;
            }
        }

        return Ok(());
    }

    pub fn print_routes(&self) {
        for (_, router) in &self.routers {
            info!("Router", "port"=> router.port.to_string(), "routes_count"=> router.routes.len().to_string(), "listen_fd"=> router.listen_fd.to_string());
            for route in router.routes.keys() {
                info!("", "route"=> route);
            }
        }
    }
}
