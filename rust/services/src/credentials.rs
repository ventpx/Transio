//! OS-backed credential storage for keys entered into the Rust edition.
//! Operations can wait for the desktop keyring; call them off the GUI thread.
//! A missing credential, a locked keyring and a malformed identifier are
//! distinct outcomes. No plaintext fallback is used.

use keyring::{Entry, Error};
use sha2::{Digest, Sha256};
use thiserror::Error;

const NAMESPACE: &str = "org.easydict.rust-desktop.service-credentials.v1";

#[derive(Debug, Error)]
pub enum CredentialError {
    #[error("Invalid service credential identifier.")]
    Invalid,
    #[error("Unlock the system credential store and try again.")]
    Locked,
    #[error("The system credential store is unavailable.")]
    Unavailable,
}

fn store_error(error: Error) -> CredentialError {
    match error {
        Error::NoStorageAccess(_) => CredentialError::Locked,
        Error::TooLong(..) | Error::Invalid(..) => CredentialError::Invalid,
        _ => CredentialError::Unavailable,
    }
}

fn entry(id: &str) -> Result<Entry, CredentialError> {
    if id.is_empty()
        || id.len() > 128
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'-' | b'_'))
    {
        return Err(CredentialError::Invalid);
    }
    Entry::new(NAMESPACE, id).map_err(store_error)
}

/// Bind the credential to the exact OpenAI-compatible endpoint. Switching
/// servers does not transfer the old server's saved bearer token.
pub fn custom_id(endpoint: &str) -> Result<String, CredentialError> {
    let mut endpoint = super::endpoint_url(endpoint).map_err(|_| CredentialError::Invalid)?;
    endpoint.set_fragment(None);
    Ok(format!(
        "CustomOpenAI:{}",
        hex::encode(Sha256::digest(endpoint.as_str().as_bytes()))
    ))
}

pub fn load(id: &str) -> Result<Option<String>, CredentialError> {
    match entry(id)?.get_password() {
        Ok(secret) => Ok(Some(secret)),
        Err(Error::NoEntry) => Ok(None),
        Err(error) => Err(store_error(error)),
    }
}

pub fn save(id: &str, value: &str) -> Result<(), CredentialError> {
    if value.is_empty() {
        return Err(CredentialError::Invalid);
    }
    entry(id)?.set_password(value).map_err(store_error)
}

pub fn remove(id: &str) -> Result<(), CredentialError> {
    match entry(id)?.delete_credential() {
        Ok(()) | Err(Error::NoEntry) => Ok(()),
        Err(error) => Err(store_error(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_keys_are_scoped_to_the_http_destination() {
        let id = custom_id("https://EXAMPLE.org:443/v1/chat/completions").unwrap();
        assert_eq!(
            id,
            custom_id("https://example.org/v1/chat/completions#fragment").unwrap()
        );
        assert_ne!(
            id,
            custom_id("https://other.example.org/v1/chat/completions").unwrap()
        );
        assert_ne!(
            id,
            custom_id("https://example.org/other/chat/completions").unwrap()
        );
        assert!(custom_id("file:///tmp/credentials").is_err());
    }
}
