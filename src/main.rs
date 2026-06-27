use crate::{
    handlers::cgi::{CgiConfig, handler as cgi_handler},
    handlers::redirect::{RedirectConfig, handler as redirect_handler},
    http::{models::StatusCode, response::Response, server::Server},
};

mod handlers;
mod http;
mod utils;
fn main() -> Result<(), std::io::Error> {
    let mut server = Server::new()?;
    let r1 = server.new_router(8080)?;
    r1.add_route("GET /", |_r| {
        Response::text_response(StatusCode::Ok, "Hello, world!")
    });
    r1.add_route("POST /upload", |r| {
        let data = String::from_utf8_lossy(&r.data.body);
        Response::text_response(StatusCode::Ok, &format!("Received: {}", data))
    });
    r1.add_route(
        "GET /redirect",
        redirect_handler(RedirectConfig {
            status_code: 301,
            target: "http://127.0.0.1:8080/".to_string(),
        }),
    );
    r1.add_route(
        "GET /cgi",
        cgi_handler(CgiConfig {
            script_path: "./www/cgi/index.py".to_string(),
            cgi_interpreter: "/usr/bin/python3".to_string(),
        }),
    );
    r1.add_route(
        "POST /cgi",
        cgi_handler(CgiConfig {
            script_path: "./www/cgi/index.py".to_string(),
            cgi_interpreter: "/usr/bin/python3".to_string(),
        }),
    );
    server.print_routes();

    info!("Server listening on port 8080");
    server.listen_and_serve()?;
    Ok(())
}
