use crate::http::{
    models::{Response, StatusCode},
    server::Server,
};

mod handlers;
mod http;
mod utils;
fn main() -> Result<(), std::io::Error> {
    let mut server = Server::new()?;
    let mut r1 = server.new_router(8080)?;
    r1.add_route("GET /", |_r| {
        Response::text_response(StatusCode::Ok, "Hello, world!")
    });
    server.add_router(r1);
    server.print_routes();

    info!("Server listening on port 8080");
    loop {
        server.listen_and_serve()?;
    }
}
