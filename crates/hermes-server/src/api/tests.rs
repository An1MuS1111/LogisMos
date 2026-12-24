//! Run with `docker/postgres/test.sh`. Each test gets an empty database of its own.

use std::net::SocketAddr;

use axum::{
    Router,
    body::{Body, to_bytes},
    extract::ConnectInfo,
    http::{
        HeaderMap, Method, Request, StatusCode,
        header::{CONTENT_TYPE, COOKIE, ORIGIN, RETRY_AFTER, SET_COOKIE},
    },
};
use hermes_auth::MIGRATOR;
use hermes_config::AuthConfig;
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";
const OUR_ORIGIN: &str = "http://localhost:8080";

fn config(key: u8) -> AuthConfig {
    AuthConfig {
        session_key: [key; 64],
        public_origin: OUR_ORIGIN.into(),
    }
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Value,
}

impl Reply {
    /// The cookie as a browser would send it back: `name=value`.
    fn cookie(&self) -> String {
        let cookie = self.headers[SET_COOKIE].to_str().unwrap();
        cookie.split(';').next().unwrap().to_owned()
    }
}

/// One running server and one client of it.
struct Client {
    app: Router,
    ip: [u8; 4],
}

impl Client {
    fn new(db: &PgPool) -> Self {
        Self {
            app: super::router(db.clone(), &config(1)),
            ip: [10, 0, 0, 1],
        }
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        headers: &[(&str, &str)],
        body: String,
    ) -> Reply {
        let mut request = Request::builder().method(method).uri(path);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let mut request = request.body(Body::from(body)).unwrap();
        let addr = SocketAddr::from((self.ip, 1234));
        request.extensions_mut().insert(ConnectInfo(addr));

        let response = self.app.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let body = to_bytes(body, usize::MAX).await.unwrap();
        Reply {
            status: parts.status,
            headers: parts.headers,
            body: serde_json::from_slice(&body).unwrap_or_default(),
        }
    }

    async fn post(&self, path: &str, body: Value, extra: &[(&str, &str)]) -> Reply {
        let mut headers = vec![(CONTENT_TYPE.as_str(), "application/json")];
        headers.extend(extra);
        self.send(Method::POST, path, &headers, body.to_string())
            .await
    }

    async fn sign_up(&self, email: &str, password: &str) -> Reply {
        let body = json!({ "email": email, "password": password });
        self.post("/api/auth/sign-up", body, &[]).await
    }

    async fn log_in(&self, email: &str, password: &str) -> Reply {
        let body = json!({ "email": email, "password": password });
        self.post("/api/auth/login", body, &[]).await
    }

    async fn me(&self, cookie: &str) -> Reply {
        let headers = [(COOKIE.as_str(), cookie)];
        self.send(Method::GET, "/api/me", &headers, String::new())
            .await
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn sign_up_works_once_per_email(db: PgPool) {
    let client = Client::new(&db);

    let reply = client.sign_up("rafi@x.com", PASSWORD).await;
    assert_eq!(reply.status, StatusCode::CREATED);
    assert!(reply.body["user_id"].is_string() && reply.body["tenant_id"].is_string());
    assert!(!reply.body.to_string().contains("argon2"));

    let reply = client.sign_up("RAFI@x.com", PASSWORD).await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.body["error"], "email_taken");
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn sign_up_rejects_bad_input(db: PgPool) {
    let client = Client::new(&db);

    let reply = client.sign_up("rafi", PASSWORD).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.body["error"], "invalid_email");

    let reply = client.sign_up("rafi@x.com", "too short").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.body["error"], "password_length");

    let reply = client.sign_up("rafi@x.com", &"a".repeat(5000)).await;
    assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);

    // What an HTML form on another site could send without the browser asking us first.
    let body = json!({ "email": "rafi@x.com", "password": PASSWORD }).to_string();
    let headers = [(CONTENT_TYPE.as_str(), "text/plain")];
    let reply = client
        .send(Method::POST, "/api/auth/sign-up", &headers, body)
        .await;
    assert_eq!(reply.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);

    // Errors must not repeat what was sent.
    let reply = client
        .post("/api/auth/sign-up", json!("my secret password"), &[])
        .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(!reply.body.to_string().contains("secret"));
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn internal_errors_reveal_nothing(db: PgPool) {
    sqlx::query("DROP TABLE users CASCADE")
        .execute(&db)
        .await
        .unwrap();

    let reply = Client::new(&db).sign_up("rafi@x.com", PASSWORD).await;
    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!reply.body.to_string().contains("users"), "{}", reply.body);
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn log_in_me_log_out(db: PgPool) {
    let client = Client::new(&db);
    let account = client.sign_up("rafi@x.com", PASSWORD).await.body;

    let login = client.log_in("Rafi@x.com", PASSWORD).await;
    assert_eq!(login.status, StatusCode::OK);
    let attributes = login.headers[SET_COOKIE].to_str().unwrap();
    for expected in ["HttpOnly", "Secure", "SameSite=Lax", "Path=/", "Max-Age=4"] {
        assert!(attributes.contains(expected), "{expected}: {attributes}");
    }

    let cookie = login.cookie();
    let me = client.me(&cookie).await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["user_id"], account["user_id"]);
    assert_eq!(me.body["tenant_id"], account["tenant_id"]);
    assert_eq!(me.body["email"], "rafi@x.com");
    assert_eq!(me.body["role"], "owner");
    // Requests must only read the session: see `session::LIFETIME`.
    assert!(!me.headers.contains_key(SET_COOKIE));

    let logout = client
        .post("/api/auth/logout", json!({}), &[("cookie", &cookie)])
        .await;
    assert_eq!(logout.status, StatusCode::NO_CONTENT);
    // Gone on the server too, so a stolen copy of the cookie is worthless.
    assert_eq!(client.me(&cookie).await.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn login_failures_look_the_same(db: PgPool) {
    let client = Client::new(&db);
    client.sign_up("rafi@x.com", PASSWORD).await;

    let wrong_password = client.log_in("rafi@x.com", "wrong password here").await;
    let wrong_email = client.log_in("nobody@x.com", PASSWORD).await;

    assert_eq!(wrong_password.status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong_email.status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong_password.body, wrong_email.body);
    for reply in [wrong_password, wrong_email] {
        assert!(!reply.headers.contains_key(SET_COOKIE));
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn me_needs_a_valid_session(db: PgPool) {
    let client = Client::new(&db);
    client.sign_up("rafi@x.com", PASSWORD).await;
    let cookie = client.log_in("rafi@x.com", PASSWORD).await.cookie();

    // An id straight from the database is not enough without our signature.
    let id: String = sqlx::query_scalar("SELECT id FROM sessions")
        .fetch_one(&db)
        .await
        .unwrap();
    for bad in ["", "hermes_session=x", &format!("hermes_session={id}")] {
        assert_eq!(client.me(bad).await.status, StatusCode::UNAUTHORIZED);
    }

    // Signed with another key.
    let other = Client {
        app: super::router(db.clone(), &config(2)),
        ip: client.ip,
    };
    assert_eq!(other.me(&cookie).await.status, StatusCode::UNAUTHORIZED);

    assert_eq!(client.me(&cookie).await.status, StatusCode::OK);
    sqlx::query("UPDATE sessions SET expiry_date = now() - interval '1 second'")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(client.me(&cookie).await.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn losing_the_membership_takes_effect_at_once(db: PgPool) {
    let client = Client::new(&db);
    client.sign_up("rafi@x.com", PASSWORD).await;
    let cookie = client.log_in("rafi@x.com", PASSWORD).await.cookie();
    assert_eq!(client.me(&cookie).await.status, StatusCode::OK);

    sqlx::query("DELETE FROM memberships")
        .execute(&db)
        .await
        .unwrap();
    assert_eq!(client.me(&cookie).await.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn logging_in_replaces_the_old_session(db: PgPool) {
    let client = Client::new(&db);
    client.sign_up("a@x.com", PASSWORD).await;
    client.sign_up("b@x.com", PASSWORD).await;
    let old = client.log_in("a@x.com", PASSWORD).await.cookie();

    let body = json!({ "email": "b@x.com", "password": PASSWORD });
    let login = client
        .post("/api/auth/login", body, &[("cookie", &old)])
        .await;
    let new = login.cookie();

    assert_ne!(old, new);
    assert_eq!(client.me(&old).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(client.me(&new).await.body["email"], "b@x.com");
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn other_websites_cannot_change_anything(db: PgPool) {
    let client = Client::new(&db);
    client.sign_up("rafi@x.com", PASSWORD).await;
    let cookie = client.log_in("rafi@x.com", PASSWORD).await.cookie();
    let log_out = async |header: (&str, &str)| {
        let headers = [("cookie", cookie.as_str()), header];
        client.post("/api/auth/logout", json!({}), &headers).await
    };

    for foreign in [
        (ORIGIN.as_str(), "https://evil.example"),
        (ORIGIN.as_str(), "http://localhost:8080.evil.example"),
        (ORIGIN.as_str(), "null"),
        ("sec-fetch-site", "cross-site"),
        ("sec-fetch-site", "same-site"),
    ] {
        let reply = log_out(foreign).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{foreign:?}");
    }
    assert_eq!(client.me(&cookie).await.status, StatusCode::OK);

    let reply = log_out((ORIGIN.as_str(), OUR_ORIGIN)).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn password_guessing_is_slowed_down(db: PgPool) {
    let mut client = Client::new(&db);
    // Malformed, so no hashing makes the test slow. They count all the same.
    let guess = async |client: &Client| client.post("/api/auth/login", json!({}), &[]).await;

    for _ in 0..10 {
        let reply = guess(&client).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let reply = guess(&client).await;
    assert_eq!(reply.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(reply.body["error"], "too_many_requests");
    assert!(reply.headers.contains_key(RETRY_AFTER));

    // Being limited does not affect the rest of the API, or anyone else.
    assert_eq!(client.me("").await.status, StatusCode::UNAUTHORIZED);
    client.ip = [10, 0, 0, 2];
    let reply = guess(&client).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
}
