#!/usr/bin/env bash
# Creates the Hermes buckets, a policy limited to them, and the hermes-svc user.
# Safe to run again: existing buckets are kept, the user and policy are updated.
#
# Needs the RustFS CLI on your PATH:  cargo install rustfs-cli
set -euo pipefail

cd "$(dirname "$0")/.."

if [[ ! -f .env ]]; then
  echo "error: docker/.env not found. Run: cp .env.example .env  (then set the secrets)" >&2
  exit 1
fi
set -a
# shellcheck disable=SC1091
source .env
set +a

: "${RUSTFS_ACCESS_KEY:?missing in .env}"
: "${RUSTFS_SECRET_KEY:?missing in .env}"
: "${HERMES_SVC_ACCESS_KEY:?missing in .env}"
: "${HERMES_SVC_SECRET_KEY:?missing in .env}"
PREFIX="${HERMES_BUCKET_PREFIX:-hermes-local}"
ENDPOINT="${RUSTFS_ENDPOINT:-http://localhost:9000}"
ALIAS="hermes-local"
POLICY="hermes-svc-rw"

if ! command -v rc >/dev/null 2>&1; then
  echo "error: 'rc' not found. Install the RustFS CLI: cargo install rustfs-cli" >&2
  exit 1
fi

echo "Waiting for RustFS at $ENDPOINT ..."
for _ in $(seq 1 30); do
  if curl -fsS "$ENDPOINT/health" >/dev/null 2>&1; then break; fi
  sleep 1
done
curl -fsS "$ENDPOINT/health" >/dev/null || { echo "error: RustFS is not responding" >&2; exit 1; }

rc alias set "$ALIAS" "$ENDPOINT" "$RUSTFS_ACCESS_KEY" "$RUSTFS_SECRET_KEY" >/dev/null

for suffix in landing lake artifacts system; do
  bucket="$PREFIX-$suffix"
  rc bucket create --ignore-existing "$ALIAS/$bucket" >/dev/null
  echo "bucket $bucket: ready"
done

policy_file="$(mktemp)"
trap 'rm -f "$policy_file"' EXIT
sed "s/__PREFIX__/$PREFIX/g" rustfs/hermes-svc-policy.json > "$policy_file"

rc admin policy create "$ALIAS" "$POLICY" "$policy_file" >/dev/null
echo "policy $POLICY: applied"

rc admin user add "$ALIAS" "$HERMES_SVC_ACCESS_KEY" "$HERMES_SVC_SECRET_KEY" >/dev/null
echo "user $HERMES_SVC_ACCESS_KEY: ready"

if rc admin policy attach "$ALIAS" "$POLICY" --user "$HERMES_SVC_ACCESS_KEY" >/dev/null 2>&1; then
  echo "policy $POLICY: attached to $HERMES_SVC_ACCESS_KEY"
else
  echo "policy $POLICY: already attached to $HERMES_SVC_ACCESS_KEY (or attach failed; check the console)"
fi

echo
echo "Done. Hermes connects as '$HERMES_SVC_ACCESS_KEY' to $ENDPOINT"
