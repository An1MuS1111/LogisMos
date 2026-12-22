# Local services

RustFS (S3-compatible object storage) for local development.

## First run

```bash
cd docker
cp .env.example .env          # set real secrets: openssl rand -base64 24
docker compose up -d
cargo install rustfs-cli      # once, provides the `rc` command
./rustfs/bootstrap.sh         # buckets, policy and the hermes-svc user
```

Then copy `../.cargo/config.toml.example` to `../.cargo/config.toml` and set
`HERMES_STORAGE_SECRET_ACCESS_KEY` to the same value as `HERMES_SVC_SECRET_KEY`.

## Endpoints

| What | From your machine | From another container in this compose file |
|---|---|---|
| S3 API | http://localhost:9000 | http://rustfs:9000 |
| Console | http://localhost:9001 | - |

Log in to the console with the root keys (`RUSTFS_ACCESS_KEY` / `RUSTFS_SECRET_KEY`).
Hermes services use only the `hermes-svc` user.

## Everyday commands

```bash
docker compose ps                 # status
docker compose logs -f rustfs     # logs
docker compose down               # stop, keep data
docker compose down --volumes     # stop and DELETE all stored data
rc bucket list hermes-local/      # list buckets (alias created by bootstrap.sh)
curl -fsS http://localhost:9000/health
```
