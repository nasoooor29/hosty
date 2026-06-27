use crate::http::{models::StatusCode, response::Response, server::Server};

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
    r1.add_route("GET /redirect", |_r| Response::redirect("/"));
    server.print_routes();

    info!("Server listening on port 8080");
    server.listen_and_serve()?;
    Ok(())
}
