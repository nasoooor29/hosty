use std::{collections::HashMap, mem, os::fd::RawFd, time::Duration};

use libc::EPOLLIN;

use crate::{
    error,
    http::router::Router,
    info,
    utils::helpers::{create_epoll, epoll_wait_blocking, should_drop},
};

const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const DEFAULT_BODY_SIZE_LIMIT: usize = 1024 * 1;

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
    pub fn new_router(&mut self, port: u16) -> Result<&mut Router, std::io::Error> {
        let router = Router::new(
            port,
            self.epfd,
            DEFAULT_REQUEST_TIMEOUT,
            DEFAULT_BODY_SIZE_LIMIT,
        )?;
        let listen_fd = router.listen_fd;

        self.routers.insert(listen_fd, router);

        Ok(self
            .routers
            .get_mut(&listen_fd)
            .expect("router was just inserted"))
    }
    pub fn listen_and_serve(&mut self) -> Result<(), std::io::Error> {
        for router in self.routers.values_mut() {
            info!("Router listening on port", "port" => router.port.to_string());
        }
        loop {
            self.serve()?;
        }
    }

    fn serve(&mut self) -> Result<(), std::io::Error> {
        let n = epoll_wait_blocking(self.epfd, &mut self.events)?;
        for i in 0..n {
            let (fd, flags) = {
                let event = &self.events[i];
                (event.u64 as RawFd, event.events)
            };
            if let Some(router) = self.routers.get_mut(&fd) {
                if should_drop(flags) {
                    error!("listen socket error", "fd" => fd);
                    continue;
                }

                if (flags & EPOLLIN as u32) != 0 {
                    router.handle_listen()?;
                }
                continue;
            }

            let Some(router) = self
                .routers
                .values_mut()
                .find(|router| router.conns.contains_key(&fd))
            else {
                error!("event for unknown fd", "fd" => fd);
                continue;
            };

            if should_drop(flags) {
                router.drop_conn(fd)?;
                continue;
            }
            if (flags & EPOLLIN as u32) != 0 {
                if let Err(e) = router.handle_client_readable(fd) {
                    error!("read error", "fd" => fd, "error" => e);
                    router.drop_conn(fd)?;
                    continue;
                }
            }

            if router.conns.contains_key(&fd)
                && ((flags & libc::EPOLLOUT as u32) != 0 || (flags & EPOLLIN as u32) != 0)
            {
                if let Err(e) = router.handle_client_writable(fd) {
                    error!("write error", "fd" => fd, "error" => e);
                    router.drop_conn(fd)?;
                    continue;
                }
            }
        }

        for router in self.routers.values_mut() {
            router.drop_timed_out_requests()?;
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
