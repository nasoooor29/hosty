#!/usr/bin/env bash
set -euo pipefail

PORT="${HOSTY_PORT:-8080}"
WAIT_SECONDS="${HOSTY_TIMEOUT_WAIT_SECONDS:-32}"
LOG_FILE="${TMPDIR:-/tmp}/hosty-request-timeout.log"

cargo run >"$LOG_FILE" 2>&1 &
SERVER_PID=$!

cleanup() {
  kill "$SERVER_PID" >/dev/null 2>&1 || true
  wait "$SERVER_PID" >/dev/null 2>&1 || true
}
trap cleanup EXIT

echo "starting hosty on port $PORT"

READY=0
for _ in {1..50}; do
  if exec 9<>"/dev/tcp/127.0.0.1/$PORT" 2>/dev/null; then
    exec 9>&-
    exec 9<&-
    READY=1
    break
  fi
  sleep 0.1
done

if [[ "$READY" -ne 1 ]]; then
  echo "server did not start; see $LOG_FILE"
  exit 1
fi

exec 3<>"/dev/tcp/127.0.0.1/$PORT"
printf 'GET / HTTP/1.1\r\nHost: localhost\r\n' >&3

echo "sent partial request; waiting ${WAIT_SECONDS}s for router timeout"
sleep "$WAIT_SECONDS"

printf '\r\n' >&3 || true

if IFS= read -r -t 2 response <&3 && [[ "$response" == *"200 OK"* ]]; then
  echo "request timeout failed: stale connection received a response"
  exit 1
fi

echo "request timeout passed"
