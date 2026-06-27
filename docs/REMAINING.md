- Configuration system
  - [ ] Parse config file
  - [ ] Multiple servers/ports
  - [ ] Server names/host matching
  - [ ] Default server per host:port
  - [ ] Detect invalid/duplicate port configs

- Routing
  - [ ] Route roots/directories
  - [ ] Accepted methods per route
  - [ ] Redirects
  - [ ] Default index files
  - [ ] Directory listing on/off
  - [ ] CGI extension mapping

- HTTP request handling
  - [x] Request body parsing
  - [x] `Content-Length`
  - [x] Chunked requests
  - [x] Client body size limits
  - [x] Request timeouts

- HTTP methods
  - [ ] Real `GET` static file serving
  - [ ] Real `POST`
  - [ ] Real `DELETE`
  - [ ] Correct status codes
  - [ ] `405 Method Not Allowed`

- Static files
  - [ ] Serve full websites
  - [ ] MIME/content headers
  - [ ] Directory handling
  - [ ] Wrong URL handling
  - [ ] File upload/download integrity

- Error handling
  - [ ] Default pages for `400`, `403`, `404`, `405`, `413`, `500`
  - [ ] Custom error pages from config

- Cookies and sessions
  - [ ] Session creation/storage
  - [ ] `Set-Cookie`
  - [ ] Session validation/usage

- CGI
  - [ ] Execute one CGI type
  - [ ] Pass body to CGI
  - [ ] Support chunked/unchunked CGI input
  - [ ] Set CGI environment variables like `PATH_INFO`
  - [ ] Correct CGI working directory

- Epoll/non-blocking compliance
  - [ ] All reads/writes through `epoll`
  - [ ] One read/write per client per event
  - [ ] Non-blocking I/O everywhere

- Testing and audit readiness
  - [ ] Browser tests
  - [ ] Config tests
  - [ ] Method tests
  - [ ] CGI tests
  - [ ] Upload tests
  - [ ] `siege` stress test
  - [ ] Memory leak checks
  - [ ] Hanging connection checks
