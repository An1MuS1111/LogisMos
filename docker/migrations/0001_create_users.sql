CREATE TABLE users (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    email         text NOT NULL,
    password_hash text NOT NULL,
    created_at    timestamptz NOT NULL DEFAULT now()
);

-- One account per address, however it is capitalized. Look users up by lower(email).
CREATE UNIQUE INDEX users_email_key ON users (lower(email));
