-- Browser sessions. The columns are dictated by tower-sessions-sqlx-store.
CREATE TABLE sessions (
    id          text PRIMARY KEY NOT NULL,
    data        bytea NOT NULL,
    expiry_date timestamptz NOT NULL
);

CREATE INDEX sessions_expiry_date_idx ON sessions (expiry_date);
