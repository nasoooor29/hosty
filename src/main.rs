use crate::http::server::Server;

mod config;
mod handlers;
mod http;
mod utils;
fn main() -> Result<(), std::io::Error> {
    let config_path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "hosty.json".to_string());
    let mut server = Server::from_config_file(config_path)?;
    server.print_routes();
    server.listen_and_serve()?;
    Ok(())
}
