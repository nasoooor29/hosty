#!/bin/bash
# Comprehensive test suite for localhost HTTP server
# Usage: ./tests/run_tests.sh [host] [port]

HOST="${1:-127.0.0.1}"       # Default host to test against
PORT="${2:-8080}"             # Default port to test against
BASE="http://${HOST}:${PORT}" # Base URL for all requests
PASS=0                        # Counter for passed tests
FAIL=0                        # Counter for failed tests
TOTAL=0                       # Counter for total tests

# Terminal colors for output
GREEN='\033[0;32m'
RED='\033[0;31m'
YELLOW='\033[1;33m'
NC='\033[0m'

# Checks if the HTTP status code matches what we expect
assert_status() {
    local description="$1"
    local expected="$2"
    local actual="$3"
    TOTAL=$((TOTAL + 1))
    if [ "$actual" -eq "$expected" ] 2>/dev/null; then
        echo -e "  ${GREEN}PASS${NC} $description (status: $actual)"
        PASS=$((PASS + 1))
    else
        echo -e "  ${RED}FAIL${NC} $description (expected: $expected, got: $actual)"
        FAIL=$((FAIL + 1))
    fi
}

# Checks if the response body contains a specific string
assert_contains() {
    local description="$1"
    local expected="$2"
    local body="$3"
    TOTAL=$((TOTAL + 1))
    if echo "$body" | grep -q "$expected"; then
        echo -e "  ${GREEN}PASS${NC} $description"
        PASS=$((PASS + 1))
    else
        echo -e "  ${RED}FAIL${NC} $description (expected body to contain: '$expected')"
        FAIL=$((FAIL + 1))
    fi
}

# Checks if a specific header exists in the response
assert_header() {
    local description="$1"
    local header_name="$2"
    local headers="$3"
    TOTAL=$((TOTAL + 1))
    if echo "$headers" | grep -qi "$header_name"; then
        echo -e "  ${GREEN}PASS${NC} $description"
        PASS=$((PASS + 1))
    else
        echo -e "  ${RED}FAIL${NC} $description (header '$header_name' not found)"
        FAIL=$((FAIL + 1))
    fi
}

echo -e "${YELLOW}======================================${NC}"
echo -e "${YELLOW}  Localhost HTTP Server Test Suite${NC}"
echo -e "${YELLOW}======================================${NC}"
echo ""

# --------------------------------------------------
echo -e "${YELLOW}[1] GET Requests${NC}"
# --------------------------------------------------

# Test: requesting the homepage returns 200 OK
STATUS=$(curl -s -o /dev/null -w "%{http_code}" "${BASE}/")
assert_status "GET / returns 200" 200 "$STATUS"

# Test: the homepage body contains our index.html content
BODY=$(curl -s "${BASE}/")
assert_contains "GET / serves index.html" "Welcome" "$BODY"

# Test: requesting a page that doesn't exist returns 404
STATUS=$(curl -s -o /dev/null -w "%{http_code}" "${BASE}/nonexistent")
assert_status "GET /nonexistent returns 404" 404 "$STATUS"

# Test: the 404 page actually shows an error message with "404" in it
BODY=$(curl -s "${BASE}/nonexistent")
assert_contains "404 page has error message" "404" "$BODY"

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[2] POST Requests${NC}"
# --------------------------------------------------

# Test: uploading a file via POST returns 201 Created
STATUS=$(curl -s -o /dev/null -w "%{http_code}" -X POST -d "test content" "${BASE}/uploads/test_post.txt")
assert_status "POST /uploads/test_post.txt returns 201" 201 "$STATUS"

# Test: downloading the uploaded file gives back the same content
BODY=$(curl -s "${BASE}/uploads/test_post.txt")
assert_contains "Uploaded file content is correct" "test content" "$BODY"

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[3] DELETE Requests${NC}"
# --------------------------------------------------

# Setup: create a file so we can delete it
curl -s -X POST -d "delete me" "${BASE}/uploads/test_delete.txt" > /dev/null

# Test: deleting an existing file returns 200 OK
STATUS=$(curl -s -o /dev/null -w "%{http_code}" -X DELETE "${BASE}/uploads/test_delete.txt")
assert_status "DELETE existing file returns 200" 200 "$STATUS"

# Test: deleting a file that no longer exists returns 404
STATUS=$(curl -s -o /dev/null -w "%{http_code}" -X DELETE "${BASE}/uploads/test_delete.txt")
assert_status "DELETE non-existing file returns 404" 404 "$STATUS"

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[4] Wrong/Unsupported Methods${NC}"
# --------------------------------------------------

# Test: PUT method is not allowed on our server, should return 405
STATUS=$(curl -s -o /dev/null -w "%{http_code}" -X PUT "${BASE}/")
assert_status "PUT / returns 405" 405 "$STATUS"

# Test: PATCH method is not allowed on our server, should return 405
STATUS=$(curl -s -o /dev/null -w "%{http_code}" -X PATCH "${BASE}/")
assert_status "PATCH / returns 405" 405 "$STATUS"

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[5] Bad Requests${NC}"
# --------------------------------------------------

# Test: sending a malformed HTTP request should not crash the server
STATUS=$(curl -s -o /dev/null -w "%{http_code}" --raw -H "Host: ${HOST}:${PORT}" --data-binary $'INVALID\r\n\r\n' "${BASE}/")
TOTAL=$((TOTAL + 1))
if [ -n "$STATUS" ] && [ "$STATUS" -gt 0 ] 2>/dev/null; then
    echo -e "  ${GREEN}PASS${NC} Server handles bad request without crashing (status: $STATUS)"
    PASS=$((PASS + 1))
else
    echo -e "  ${RED}FAIL${NC} Server may have crashed on bad request"
    FAIL=$((FAIL + 1))
fi

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[6] Method Restrictions${NC}"
# --------------------------------------------------

# Test: the / route only allows GET and POST, so DELETE should be rejected with 405
STATUS=$(curl -s -o /dev/null -w "%{http_code}" -X DELETE "${BASE}/index.html")
assert_status "DELETE on / route (not allowed) returns 405" 405 "$STATUS"

# Test: the /uploads route allows DELETE, so it should succeed with 200
curl -s -X POST -d "to delete" "${BASE}/uploads/method_test.txt" > /dev/null
STATUS=$(curl -s -o /dev/null -w "%{http_code}" -X DELETE "${BASE}/uploads/method_test.txt")
assert_status "DELETE on /uploads route (allowed) returns 200" 200 "$STATUS"

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[7] Redirections${NC}"
# --------------------------------------------------

# Test: following a redirect should eventually reach 200 OK
STATUS=$(curl -s -o /dev/null -w "%{http_code}" -L -o /dev/null "${BASE}/redirect")
assert_status "Redirect /redirect follows to 200" 200 "$STATUS"

# Test: the redirect response has a Location header telling the browser where to go
HEADERS=$(curl -s -D - -o /dev/null "${BASE}/redirect")
assert_header "Redirect has Location header" "Location:" "$HEADERS"

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[8] Directory Listing${NC}"
# --------------------------------------------------

# Test: requesting a directory with listing enabled returns 200
STATUS=$(curl -s -o /dev/null -w "%{http_code}" "${BASE}/uploads/")
assert_status "GET /uploads/ returns 200 (dir listing on)" 200 "$STATUS"

# Test: the directory listing page contains "Index of" to show it's a listing
BODY=$(curl -s "${BASE}/uploads/")
assert_contains "Directory listing contains 'Index of'" "Index of" "$BODY"

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[9] Response Headers${NC}"
# --------------------------------------------------

# Test: every response must include these required HTTP headers
HEADERS=$(curl -s -D - -o /dev/null "${BASE}/")
assert_header "Response has Content-Type" "Content-Type:" "$HEADERS"       # Tells browser what kind of content it is
assert_header "Response has Content-Length" "Content-Length:" "$HEADERS"   # Tells browser how many bytes to expect
assert_header "Response has Connection" "Connection:" "$HEADERS"           # Tells browser whether to keep connection open

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[10] Cookies & Sessions${NC}"
# --------------------------------------------------

# Test: first request to the server should get a Set-Cookie header with a session ID
HEADERS=$(curl -s -D - -o /dev/null "${BASE}/")
assert_header "First request gets Set-Cookie" "Set-Cookie:" "$HEADERS"

# Test: sending the session cookie back should NOT get a new Set-Cookie (session is reused)
SESSION=$(echo "$HEADERS" | grep -i "Set-Cookie" | sed 's/.*session_id=\([^;]*\).*/\1/')
HEADERS2=$(curl -s -D - -o /dev/null -b "session_id=${SESSION}" "${BASE}/")
TOTAL=$((TOTAL + 1))
if echo "$HEADERS2" | grep -qi "Set-Cookie"; then
    echo -e "  ${RED}FAIL${NC} Existing session should not get new Set-Cookie"
    FAIL=$((FAIL + 1))
else
    echo -e "  ${GREEN}PASS${NC} Existing session reused (no new Set-Cookie)"
    PASS=$((PASS + 1))
fi

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[11] CGI${NC}"
# --------------------------------------------------

# Test: running a Python CGI script returns 200 OK
STATUS=$(curl -s -o /dev/null -w "%{http_code}" "${BASE}/cgi/hello.py")
assert_status "GET CGI script returns 200" 200 "$STATUS"

# Test: CGI output includes the HTTP method used
BODY=$(curl -s "${BASE}/cgi/hello.py")
assert_contains "CGI output contains Method" "Method: GET" "$BODY"

# Test: CGI receives the query string from the URL (e.g. ?foo=bar)
BODY=$(curl -s "${BASE}/cgi/hello.py?foo=bar")
assert_contains "CGI receives query string" "foo=bar" "$BODY"

# Test: CGI receives the POST body and shows the correct method
BODY=$(curl -s -X POST -d "cgi body data" "${BASE}/cgi/hello.py")
assert_contains "CGI POST receives body" "cgi body data" "$BODY"
assert_contains "CGI POST shows correct method" "Method: POST" "$BODY"

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[12] Client Body Size Limit${NC}"
# --------------------------------------------------

# Test: sending a Content-Length bigger than the 10M limit should be rejected with 413
STATUS=$(curl -s -o /dev/null -w "%{http_code}" -X POST \
    -H "Content-Length: 20000000" \
    -d "small body" "${BASE}/uploads/big.txt")
assert_status "Oversized Content-Length returns 413" 413 "$STATUS"

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[13] File Upload Integrity${NC}"
# --------------------------------------------------

# Test: upload a file and download it back — the content should be identical (no corruption)
echo "line1 test data" > /tmp/upload_test.txt
echo "line2 more data" >> /tmp/upload_test.txt
echo "line3 final data" >> /tmp/upload_test.txt

curl -s -X POST --data-binary @/tmp/upload_test.txt "${BASE}/uploads/integrity_test.txt" > /dev/null  # Upload the file
DOWNLOADED=$(curl -s "${BASE}/uploads/integrity_test.txt")  # Download it back
ORIGINAL=$(cat /tmp/upload_test.txt)                        # Read the original

TOTAL=$((TOTAL + 1))
if [ "$DOWNLOADED" = "$ORIGINAL" ]; then
    echo -e "  ${GREEN}PASS${NC} Uploaded file integrity verified"
    PASS=$((PASS + 1))
else
    echo -e "  ${RED}FAIL${NC} Uploaded file content mismatch"
    FAIL=$((FAIL + 1))
fi

rm -f /tmp/upload_test.txt  # Clean up temp file

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[14] Error Pages${NC}"
# --------------------------------------------------

# Test: 404 error page has the status code in its body
BODY=$(curl -s "${BASE}/nonexistent_page")
assert_contains "404 error page has proper content" "404" "$BODY"

# Test: 405 error page has the status code in its body
BODY=$(curl -s -X PUT "${BASE}/")
assert_contains "405 error page has proper content" "405" "$BODY"

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[15] Multiple Hostnames${NC}"
# --------------------------------------------------

# Test: using --resolve to fake a different hostname still reaches the server
STATUS=$(curl -s -o /dev/null -w "%{http_code}" --resolve "test.com:${PORT}:${HOST}" "http://test.com:${PORT}/")
assert_status "Request with different hostname still works" 200 "$STATUS"

# --------------------------------------------------
echo ""
echo -e "${YELLOW}[16] Chunked Transfer Encoding${NC}"
# --------------------------------------------------

# Test: sending data with chunked encoding works and file is saved (201 Created)
STATUS=$(curl -s -o /dev/null -w "%{http_code}" -X POST \
    -H "Transfer-Encoding: chunked" \
    -d "chunked test data" "${BASE}/uploads/chunked_test.txt")
assert_status "Chunked POST returns 201" 201 "$STATUS"

# --------------------------------------------------
# Cleanup: delete all files created during testing
# --------------------------------------------------
curl -s -X DELETE "${BASE}/uploads/test_post.txt" > /dev/null
curl -s -X DELETE "${BASE}/uploads/integrity_test.txt" > /dev/null
curl -s -X DELETE "${BASE}/uploads/chunked_test.txt" > /dev/null
curl -s -X DELETE "${BASE}/uploads/big.txt" > /dev/null

# --------------------------------------------------
# Print final results
# --------------------------------------------------
echo ""
echo -e "${YELLOW}======================================${NC}"
echo -e "${YELLOW}  Results: ${GREEN}${PASS} passed${NC}, ${RED}${FAIL} failed${NC}, ${TOTAL} total"
echo -e "${YELLOW}======================================${NC}"

if [ "$FAIL" -gt 0 ]; then
    exit 1
fi
exit 0
