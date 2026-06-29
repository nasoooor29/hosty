#!/bin/bash
# Stress test using siege to verify server availability under heavy load
# Usage: ./tests/stress_test.sh [host] [port]

HOST="${1:-127.0.0.1}"  # Default host to stress test
PORT="${2:-8080}"        # Default port to stress test

# Install siege if it's not already on the system
echo "Installing siege if not present..."
which siege > /dev/null 2>&1 || sudo apt install -y siege

echo ""
echo "========================================"
echo "  Siege Stress Test"
echo "  Target: http://${HOST}:${PORT}/"
echo "  Duration: 30 seconds"
echo "========================================"
echo ""

# Run siege: -b = benchmark mode (no delays between requests)
#            -t30S = run for 30 seconds
#            -c25 = 25 concurrent users hitting the server at the same time
# This simulates 25 users all requesting the homepage non-stop for 30 seconds
siege -b -t30S -c25 "http://${HOST}:${PORT}/" 2>&1

echo ""
echo "========================================"
echo "  Availability must be >= 99.5%"  # The audit requires at least 99.5% availability
echo "========================================"
