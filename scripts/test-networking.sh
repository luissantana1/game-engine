#!/usr/bin/env bash
# Test Networking Script — Bash (Linux/macOS)
# Starts a server and two test clients.
#
# Usage: ./scripts/test-networking.sh [port] [duration_secs]
#
# Examples:
#   ./scripts/test-networking.sh              # port=8765, duration=15s
#   ./scripts/test-networking.sh 9876 30      # custom port + duration

set -euo pipefail

PORT="${1:-8765}"
DURATION="${2:-15}"
SERVER_ADDR="127.0.0.1:${PORT}"

echo "=== Building ==="
cargo build

cleanup() {
    echo ""
    echo "=== Cleaning up ==="
    kill $SERVER_PID 2>/dev/null || true
    kill $CLIENT1_PID 2>/dev/null || true
    kill $CLIENT2_PID 2>/dev/null || true
    wait 2>/dev/null || true
    echo "Done."
}
trap cleanup EXIT INT TERM

echo "=== Starting server on port ${PORT} ==="
cargo run --bin server -- "$PORT" &
SERVER_PID=$!
sleep 2

echo "=== Starting client 1 (Player1) ==="
cargo run --example test-client -- "$SERVER_ADDR" Player1 "$DURATION" &
CLIENT1_PID=$!
sleep 1

echo "=== Starting client 2 (Player2) ==="
cargo run --example test-client -- "$SERVER_ADDR" Player2 "$DURATION" &
CLIENT2_PID=$!

echo ""
echo "=== Test running for ${DURATION}s — check output above ==="

wait $CLIENT1_PID $CLIENT2_PID 2>/dev/null || true
sleep 1
echo "=== Test complete ==="
