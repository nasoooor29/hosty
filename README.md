# Hosty

Hosty is a small HTTP/1.1 server written in Rust. It uses one epoll loop, one thread, and route handlers for static files/directories, redirects, and CGI scripts.

## Running

Run with the default config:

```sh
cargo run
```

Run with another config file:

```sh
cargo run -- path/to/hosty.json
```

## Config Format

The config file is JSON and contains an array of servers. Each server creates one router/listening socket.

Server fields:

- `listen`: port number.
- `server_name`: informational name for this server. Virtual host dispatch is not implemented yet.
- `host`: accepted in config and logged. Listening currently binds to `0.0.0.0` internally.
- `client_max_body_size`: body limit such as `1024`, `10K`, `10M`, or `1G`.
- `error_page`: map of status code strings to custom HTML files.
- `routes`: route list.

Route types:

- `static`: uses the directory manager handler with `path`, `methods`, `root`, optional `index`, and `directory_listing`.
- `redirect`: uses `path`, optional `methods`, `status_code`, and `target`.
- `cgi`: uses `path`, optional `methods`, `script_path`, and `cgi_interpreter`.

## Caveats

- Duplicate `listen` ports are rejected during config loading. The current router model is one router per port, so two server blocks cannot share the same port yet.
- `server_name` and request `Host` matching are not implemented yet. The first matching port owns all requests on that port.
- A route ending in `/` is a prefix route. For example, `/uploads/` matches `/uploads/file.txt`. A route without trailing `/` is exact, so `/redirect` does not match `/redirect/anything`.
- Static config paths like `/uploads` are registered as prefix routes internally, because the directory manager serves files below that mount point.
- CGI config maps a route to one script path. Extension-based CGI dispatch is not implemented yet.
- If a custom `error_page` file is missing or an unsupported status code is used, config loading fails before the server starts.
