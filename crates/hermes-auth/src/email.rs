use crate::{AuthError, AuthResult};

/// The longest address SMTP can deliver to.
const MAX_EMAIL_LEN: usize = 254;

/// A lowercase address that looks like `name@domain.tld`.
///
/// Only a sanity check: the one real proof that an address works is a mail sent to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Email(String);

impl Email {
    pub fn new(email: &str) -> AuthResult<Self> {
        let email = email.trim().to_ascii_lowercase();

        let is_valid = email.len() <= MAX_EMAIL_LEN
            // ASCII only, so look-alike letters cannot imitate another account.
            && email.chars().all(|c| c.is_ascii_graphic())
            && email.split_once('@').is_some_and(|(name, domain)| {
                !name.is_empty()
                    && !domain.contains('@')
                    && domain.contains('.')
                    && domain.split('.').all(|label| !label.is_empty())
            });

        if is_valid {
            Ok(Self(email))
        } else {
            Err(AuthError::InvalidEmail)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes() {
        assert_eq!(Email::new(" Rafi@X.com ").unwrap().as_str(), "rafi@x.com");
        assert!(Email::new("a.b+c@mail.example.com").is_ok());
    }

    #[test]
    fn rejects_malformed_addresses() {
        let long = format!("{}@x.com", "a".repeat(MAX_EMAIL_LEN));
        for email in [
            "",
            "a",
            "@x.com",
            "a@",
            "a@x",
            "a@x.",
            "a@.com",
            "a@b@x.com",
            "a b@x.com",
            "a@x.com\nb",
            "é@x.com",
            &long,
        ] {
            assert!(Email::new(email).is_err(), "{email:?}");
        }
    }
}
