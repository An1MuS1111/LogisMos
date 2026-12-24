use sqlx::PgPool;
use uuid::Uuid;

use crate::AuthResult;

/// What a member may do in a tenant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum Role {
    Owner,
    Admin,
    Editor,
    Viewer,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Admin => "admin",
            Self::Editor => "editor",
            Self::Viewer => "viewer",
        }
    }
}

/// Who is making a request, and in which tenant.
///
/// Can only be obtained from this crate, so having one proves that the user is a member of
/// the tenant.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct AuthContext {
    user_id: Uuid,
    email: String,
    tenant_id: Uuid,
    role: Role,
}

impl AuthContext {
    /// Looks the membership up again, so losing access takes effect on the next request.
    /// `None` if the user is not, or no longer, a member of the tenant.
    pub async fn load(db: &PgPool, user_id: Uuid, tenant_id: Uuid) -> AuthResult<Option<Self>> {
        let context = sqlx::query_as(
            "SELECT u.id AS user_id, u.email, m.tenant_id, m.role
             FROM memberships m JOIN users u ON u.id = m.user_id
             WHERE m.user_id = $1 AND m.tenant_id = $2",
        )
        .bind(user_id)
        .bind(tenant_id)
        .fetch_optional(db)
        .await?;
        Ok(context)
    }

    /// The tenant a user lands in after logging in: the one they joined first.
    pub(crate) async fn load_default(db: &PgPool, user_id: Uuid) -> AuthResult<Option<Self>> {
        let context = sqlx::query_as(
            "SELECT u.id AS user_id, u.email, m.tenant_id, m.role
             FROM memberships m JOIN users u ON u.id = m.user_id
             WHERE m.user_id = $1
             ORDER BY m.created_at, m.tenant_id
             LIMIT 1",
        )
        .bind(user_id)
        .fetch_optional(db)
        .await?;
        Ok(context)
    }

    pub fn user_id(&self) -> Uuid {
        self.user_id
    }

    pub fn email(&self) -> &str {
        &self.email
    }

    pub fn tenant_id(&self) -> Uuid {
        self.tenant_id
    }

    pub fn role(&self) -> Role {
        self.role
    }
}
