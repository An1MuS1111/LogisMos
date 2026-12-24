#!/usr/bin/env bash
# Runs the auth and server tests, including the ones that need a real Postgres.
#
# Starts a separate throwaway Postgres and removes it afterwards. Your development database
# is not touched. Needs docker.
set -euo pipefail

cd "$(dirname "$0")/../.."

IMAGE="${POSTGRES_IMAGE:-postgres:18}"
PORT="${HERMES_TEST_DB_PORT:-15432}"
NAME="hermes-test-postgres-$$"
PACKAGES=(-p hermes-auth -p hermes-server)
# Read by #[sqlx::test], which creates a database per test on this server.
export DATABASE_URL="postgres://postgres:hermes-test@127.0.0.1:$PORT/postgres"

# Compile first, so the server only runs while it is needed.
cargo test "${PACKAGES[@]}" --no-run

trap 'docker rm -f -v "$NAME" >/dev/null 2>&1 || true' EXIT
docker run -d --rm --name "$NAME" -p "127.0.0.1:$PORT:5432" \
  -e POSTGRES_PASSWORD=hermes-test "$IMAGE" >/dev/null

# Over TCP: the temporary server used during setup only listens on a socket.
ready() { docker exec "$NAME" pg_isready -h 127.0.0.1 -U postgres >/dev/null 2>&1; }
for _ in $(seq 1 60); do
  if ready; then break; fi
  sleep 0.5
done
ready || { echo "error: Postgres did not start" >&2; exit 1; }

cargo test "${PACKAGES[@]}" --no-fail-fast -- --include-ignored
