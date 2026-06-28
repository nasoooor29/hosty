- Configuration system
  - [x] Parse config file
  - [x] Multiple servers/ports
  - [ ] Server names/host matching
  - [x] Default server per host:port
  - [x] Detect invalid/duplicate port configs

- Routing
  - [x] Route roots/directories
  - [x] Accepted methods per route
  - [x] Redirects
  - [x] Default index files
  - [x] Directory listing on/off
  - [ ] CGI extension mapping

- HTTP request handling
  - [x] Request body parsing
  - [x] `Content-Length`
  - [x] Chunked requests
  - [x] Client body size limits
  - [x] Request timeouts

- HTTP methods
  - [x] Real `GET` static file serving
  - [x] Real `POST`
  - [x] Real `DELETE`
  - [x] Correct status codes
  - [x] `405 Method Not Allowed`

- Static files
  - [x] Serve full websites
  - [ ] MIME/content headers
  - [x] Directory handling
  - [x] Wrong URL handling
  - [x] File upload/download integrity

- Error handling
  - [x] Default pages for `400`, `403`, `404`, `405`, `413`, `500`
  - [x] Custom error pages from config

- Cookies and sessions
  - [x] Session creation/storage
  - [x] `Set-Cookie`
  - [x] Session validation/usage

- CGI
  - [x] Execute one CGI type
  - [x] Pass body to CGI
  - [x] Support chunked/unchunked CGI input
  - [x] Set CGI environment variables like `PATH_INFO`
  - [x] Correct CGI working directory

- Testing and audit readiness
  - [ ] Browser tests
  - [ ] Config tests
  - [ ] Method tests
  - [ ] CGI tests
  - [ ] Upload tests
  - [ ] `siege` stress test
  - [ ] Memory leak checks
  - [ ] Hanging connection checks
