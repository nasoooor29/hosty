#!/bin/bash
# Compares our server's behavior with NGINX as reference
# Usage: bash tests/nginx_compare.sh
#
# This script starts NGINX on port 9999, then sends the same requests
# to both our server (port 8080) and NGINX (port 9999) and compares
# the status codes and headers to make sure they match.

OUR_PORT="8080"
NGINX_PORT="9999"
OUR="http://127.0.0.1:${OUR_PORT}"
NGX="http://127.0.0.1:${NGINX_PORT}"

GREEN='\033[0;32m'
RED='\033[0;31m'
YELLOW='\033[1;33m'
NC='\033[0m'

PASS=0
FAIL=0
TOTAL=0

# Setup: create a temporary NGINX config that mirrors our server's setup
NGINX_CONF="/tmp/nginx_compare.conf"
NGINX_ROOT="$(cd ~/localhost/www && pwd)"

cat >"$NGINX_CONF" <<EOF
worker_processes 1;
pid /tmp/nginx_compare.pid;
error_log /tmp/nginx_compare_error.log;

events {
    worker_connections 64;
}

http {
    include /etc/nginx/mime.types;
    default_type application/octet-stream;
    access_log /tmp/nginx_compare_access.log;

    # Match our server's body size limit
    client_max_body_size 10M;

    server {
        listen ${NGINX_PORT};
        server_name localhost;
        root ${NGINX_ROOT};
        index index.html;

        # Uploads directory with autoindex (like our directory_listing)
        location /uploads/ {
            root ${NGINX_ROOT};
            autoindex on;
            dav_methods PUT DELETE;
        }

        # Custom error pages
        error_page 404 /errors/404.html;
        location /errors/ {
            root ${NGINX_ROOT}/..;
            internal;
        }
    }
}
EOF

# Start NGINX with our config
echo "Starting NGINX on port ${NGINX_PORT}..."
nginx -c "$NGINX_CONF" 2>/dev/null
sleep 1

# Check NGINX is running
if ! curl -s -o /dev/null -w "%{http_code}" "http://127.0.0.1:${NGINX_PORT}/" | grep -q "200"; then
    echo -e "${RED}Failed to start NGINX. Try: sudo nginx -c ${NGINX_CONF}${NC}"
    # Try with sudo
    sudo nginx -c "$NGINX_CONF" 2>/dev/null
    sleep 1
fi

# Compare function: sends the same request to both servers and compares status codes
compare_status() {
    local description="$1"
    local method="$2"
    local path="$3"
    local extra_args="$4"

    TOTAL=$((TOTAL + 1))

    local our_status=$(curl -s -o /dev/null -w "%{http_code}" -X "$method" $extra_args "${OUR}${path}")
    local ngx_status=$(curl -s -o /dev/null -w "%{http_code}" -X "$method" $extra_args "${NGX}${path}")

    if [ "$our_status" = "$ngx_status" ]; then
        echo -e "  ${GREEN}MATCH${NC} $description — both return $our_status"
        PASS=$((PASS + 1))
    else
        echo -e "  ${RED}DIFF${NC} $description — ours: $our_status, NGINX: $ngx_status"
        FAIL=$((FAIL + 1))
    fi
}

# Compare function: checks if both servers include the same headers
compare_headers() {
    local description="$1"
    local header="$2"
    local path="$3"

    TOTAL=$((TOTAL + 1))

    local our_has=$(curl -s -D - -o /dev/null "${OUR}${path}" | grep -ci "$header")
    local ngx_has=$(curl -s -D - -o /dev/null "${NGX}${path}" | grep -ci "$header")

    if [ "$our_has" -gt 0 ] && [ "$ngx_has" -gt 0 ]; then
        echo -e "  ${GREEN}MATCH${NC} $description — both have $header"
        PASS=$((PASS + 1))
    elif [ "$our_has" -eq 0 ] && [ "$ngx_has" -eq 0 ]; then
        echo -e "  ${GREEN}MATCH${NC} $description — neither has $header"
        PASS=$((PASS + 1))
    else
        echo -e "  ${RED}DIFF${NC} $description — ours: $our_has, NGINX: $ngx_has"
        FAIL=$((FAIL + 1))
    fi
}

echo ""
echo -e "${YELLOW}============================================${NC}"
echo -e "${YELLOW}  NGINX Comparison Test${NC}"
echo -e "${YELLOW}  Our server: port ${OUR_PORT}${NC}"
echo -e "${YELLOW}  NGINX:      port ${NGINX_PORT}${NC}"
echo -e "${YELLOW}============================================${NC}"
echo ""

# --- Status Code Comparisons ---

echo -e "${YELLOW}[1] GET existing page${NC}"
compare_status "GET /" "GET" "/"

echo ""
echo -e "${YELLOW}[2] GET non-existing page${NC}"
compare_status "GET /nonexistent" "GET" "/nonexistent"

echo ""
echo -e "${YELLOW}[3] Wrong HTTP method${NC}"
compare_status "PUT /" "PUT" "/"

echo ""
echo -e "${YELLOW}[4] Directory listing${NC}"
compare_status "GET /uploads/" "GET" "/uploads/"

echo ""
echo -e "${YELLOW}[5] GET static file (index.html)${NC}"
compare_status "GET /index.html" "GET" "/index.html"

# --- Header Comparisons ---

echo ""
echo -e "${YELLOW}[6] Response headers${NC}"
compare_headers "Content-Type present" "Content-Type:" "/"
compare_headers "Content-Length present" "Content-Length:" "/"

echo ""
echo -e "${YELLOW}[7] 404 response headers${NC}"
compare_headers "404 has Content-Type" "Content-Type:" "/nonexistent"

# --- Content Type Comparisons ---

echo ""
echo -e "${YELLOW}[8] MIME types${NC}"

TOTAL=$((TOTAL + 1))
our_ct=$(curl -s -D - -o /dev/null "${OUR}/" | grep -i "Content-Type:" | head -1 | tr -d '\r')
ngx_ct=$(curl -s -D - -o /dev/null "${NGX}/" | grep -i "Content-Type:" | head -1 | tr -d '\r')
if echo "$our_ct" | grep -qi "text/html" && echo "$ngx_ct" | grep -qi "text/html"; then
    echo -e "  ${GREEN}MATCH${NC} HTML files served as text/html"
    PASS=$((PASS + 1))
else
    echo -e "  ${RED}DIFF${NC} Content-Type mismatch — ours: $our_ct, NGINX: $ngx_ct"
    FAIL=$((FAIL + 1))
fi

# --- Body Size Limit ---

echo ""
echo -e "${YELLOW}[9] Oversized body rejection${NC}"
TOTAL=$((TOTAL + 1))
our_status=$(curl -s -o /dev/null -w "%{http_code}" -X POST -H "Content-Length: 20000000" -d "small" "${OUR}/uploads/big.txt")
ngx_status=$(curl -s -o /dev/null -w "%{http_code}" -X POST -H "Content-Length: 20000000" -d "small" "${NGX}/uploads/big.txt")
if [ "$our_status" = "413" ] && [ "$ngx_status" = "413" ]; then
    echo -e "  ${GREEN}MATCH${NC} Both reject oversized body with 413"
    PASS=$((PASS + 1))
elif [ "$our_status" = "413" ]; then
    echo -e "  ${YELLOW}OK${NC} Ours returns 413, NGINX returns $ngx_status (different rejection method)"
    PASS=$((PASS + 1))
else
    echo -e "  ${RED}DIFF${NC} Ours: $our_status, NGINX: $ngx_status"
    FAIL=$((FAIL + 1))
fi

# Cleanup: stop NGINX
echo ""
echo "Stopping NGINX..."
nginx -s stop -c "$NGINX_CONF" 2>/dev/null || sudo nginx -s stop 2>/dev/null
rm -f /tmp/nginx_compare.conf /tmp/nginx_compare.pid /tmp/nginx_compare_error.log /tmp/nginx_compare_access.log

# Results
echo ""
echo -e "${YELLOW}============================================${NC}"
echo -e "${YELLOW}  Results: ${GREEN}${PASS} match${NC}, ${RED}${FAIL} differ${NC}, ${TOTAL} total"
echo -e "${YELLOW}============================================${NC}"
echo ""
echo "Note: Minor differences are expected — NGINX has different defaults"
echo "for some edge cases. The key is that status codes and headers align"
echo "for standard operations (GET, 404, directory listing, etc.)."
