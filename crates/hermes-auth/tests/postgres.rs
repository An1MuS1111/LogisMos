//! Tests against a real Postgres. Run them with `docker/postgres/test.sh`.
//!
//! Each test gets an empty database of its own.

use hermes_auth::{
    AuthContext, AuthError, Email, MIGRATOR, Password, Role, log_in, pwd::verify_password, sign_up,
};
use sqlx::PgPool;
use uuid::Uuid;

const PASSWORD: &str = "correct horse battery";

fn email(text: &str) -> Email {
    Email::new(text).unwrap()
}

fn password() -> Password {
    Password::new(PASSWORD.to_owned()).unwrap()
}

async fn count(db: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(db).await.unwrap()
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn sign_up_creates_a_user_who_owns_a_tenant(db: PgPool) {
    let account = sign_up(&db, &email("Rafi@x.com"), password())
        .await
        .unwrap();

    let (stored_email, hash): (String, String) =
        sqlx::query_as("SELECT email, password_hash FROM users WHERE id = $1")
            .bind(account.user_id)
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(stored_email, "rafi@x.com");
    assert!(verify_password(PASSWORD, &hash).unwrap());

    let membership: (Uuid, Uuid, String) =
        sqlx::query_as("SELECT tenant_id, user_id, role FROM memberships")
            .fetch_one(&db)
            .await
            .unwrap();
    assert_eq!(
        membership,
        (account.tenant_id, account.user_id, "owner".to_owned())
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn an_email_can_be_used_once(db: PgPool) {
    // At the same moment, so the check cannot rely on looking first.
    let (lower, upper) = (email("rafi@x.com"), email("RAFI@X.COM"));
    let (a, b) = tokio::join!(
        sign_up(&db, &lower, password()),
        sign_up(&db, &upper, password()),
    );

    let failed = match (a, b) {
        (Ok(_), Err(e)) | (Err(e), Ok(_)) => e,
        other => panic!("exactly one should succeed: {other:?}"),
    };
    assert!(matches!(failed, AuthError::EmailTaken), "{failed:?}");

    // The one that lost left nothing behind.
    assert_eq!(count(&db, "SELECT count(*) FROM users").await, 1);
    assert_eq!(count(&db, "SELECT count(*) FROM tenants").await, 1);
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn the_database_ignores_email_case_too(db: PgPool) {
    let insert = "INSERT INTO users (email, password_hash) VALUES ($1, 'x')";
    sqlx::query(insert)
        .bind("a@x.com")
        .execute(&db)
        .await
        .unwrap();
    assert!(
        sqlx::query(insert)
            .bind("A@x.com")
            .execute(&db)
            .await
            .is_err()
    );
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn log_in_needs_the_right_email_and_password(db: PgPool) {
    let account = sign_up(&db, &email("rafi@x.com"), password())
        .await
        .unwrap();

    let user = log_in(&db, "RAFI@x.com", PASSWORD.into()).await.unwrap();
    assert_eq!(user.user_id(), account.user_id);
    assert_eq!(user.tenant_id(), account.tenant_id);
    assert_eq!(user.role(), Role::Owner);

    for (email, password) in [
        ("rafi@x.com", "wrong password here"),
        ("rafi@x.com", ""),
        ("nobody@x.com", PASSWORD),
        ("nobody@x.com", "not anyone's password"),
        ("not an email", PASSWORD),
    ] {
        let err = log_in(&db, email, password.into()).await.unwrap_err();
        assert!(matches!(err, AuthError::InvalidCredentials), "{err:?}");
    }
}

#[sqlx::test(migrator = "MIGRATOR")]
#[ignore = "needs Postgres"]
async fn a_context_needs_a_membership(db: PgPool) {
    let a = sign_up(&db, &email("a@x.com"), password()).await.unwrap();
    let b = sign_up(&db, &email("b@x.com"), password()).await.unwrap();

    let own = AuthContext::load(&db, a.user_id, a.tenant_id).await;
    assert!(own.unwrap().is_some());
    let other = AuthContext::load(&db, a.user_id, b.tenant_id).await;
    assert!(other.unwrap().is_none());
}
