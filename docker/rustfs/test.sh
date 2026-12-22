#!/usr/bin/env bash
# Runs every test, including the ones that need a real RustFS.
#
# Starts a separate throwaway RustFS and removes it afterwards. Your development server
# and its data are not touched. Needs docker and curl.
set -euo pipefail

cd "$(dirname "$0")/../.."

IMAGE="${RUSTFS_IMAGE:-rustfs/rustfs:1.0.4}"
PORT="${HERMES_TEST_PORT:-19000}"
NAME="hermes-test-rustfs-$$"
# Must match crates/*/tests/common/mod.rs.
ACCESS_KEY="hermes-test"
SECRET_KEY="hermes-test-secret"
export HERMES_TEST_ENDPOINT="http://127.0.0.1:$PORT"

# Compile first, so the server only runs while it is needed.
cargo test --workspace --no-run

trap 'docker rm -f "$NAME" >/dev/null 2>&1 || true' EXIT
docker run -d --rm --name "$NAME" -p "127.0.0.1:$PORT:9000" \
  -e RUSTFS_ACCESS_KEY="$ACCESS_KEY" -e RUSTFS_SECRET_KEY="$SECRET_KEY" \
  "$IMAGE" >/dev/null

for _ in $(seq 1 60); do
  if curl -fsS "$HERMES_TEST_ENDPOINT/health" >/dev/null 2>&1; then break; fi
  sleep 0.5
done
curl -fsS "$HERMES_TEST_ENDPOINT/health" >/dev/null || { echo "error: RustFS did not start" >&2; exit 1; }

# RustFS can report healthy a moment before it accepts writes, hence the retries.
for suffix in landing lake artifacts system; do
  curl -fsS -o /dev/null --retry 20 --retry-delay 1 --retry-all-errors -X PUT --aws-sigv4 "aws:amz:us-east-1:s3" \
    --user "$ACCESS_KEY:$SECRET_KEY" "$HERMES_TEST_ENDPOINT/hermes-test-$suffix"
done

cargo test --workspace --no-fail-fast -- --include-ignored
