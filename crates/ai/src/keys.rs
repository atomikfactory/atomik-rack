//! Where a provider's key lives.
//!
//! The key is read when a request is built and never stored in a record, a setting or a log:
//! [`Secret`] has no `Display`, no serialisation, and prints as dots. The operating system's
//! stores are implemented by the application; [`MemoryKeyStore`] keeps keys for this run only.

use std::collections::BTreeMap;
use std::sync::Mutex;

/// A key. It prints as dots and has to be asked for by name ([`Secret::expose`]).
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Wraps a key.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The key itself: only for the header of the request being built.
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Whether the key is empty (a local server needs none).
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(\u{2022}\u{2022}\u{2022}\u{2022})")
    }
}

/// Why a key could not be read or written.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeyError {
    /// This system has no key store the program can use.
    #[error("no key store is available: {0}")]
    Unavailable(String),
    /// The store refused.
    #[error("the key store failed: {0}")]
    Failed(String),
}

/// A store of keys by name (for example `provider:anthropic`).
pub trait KeyStore: Send + Sync {
    /// The key named `id`, if there is one.
    fn get(&self, id: &str) -> Result<Option<Secret>, KeyError>;
    /// Stores the key named `id`.
    fn set(&self, id: &str, secret: &str) -> Result<(), KeyError>;
    /// Forgets the key named `id` (not an error when there is none).
    fn delete(&self, id: &str) -> Result<(), KeyError>;
}

/// Keys held in memory for this run only: the fallback when the system has no store, and the
/// store of the tests.
#[derive(Debug, Default)]
pub struct MemoryKeyStore {
    keys: Mutex<BTreeMap<String, Secret>>,
}

impl MemoryKeyStore {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }
}

impl KeyStore for MemoryKeyStore {
    fn get(&self, id: &str) -> Result<Option<Secret>, KeyError> {
        let keys = self
            .keys
            .lock()
            .map_err(|_| KeyError::Failed("poisoned".into()))?;
        Ok(keys.get(id).cloned())
    }

    fn set(&self, id: &str, secret: &str) -> Result<(), KeyError> {
        let mut keys = self
            .keys
            .lock()
            .map_err(|_| KeyError::Failed("poisoned".into()))?;
        keys.insert(id.to_owned(), Secret::new(secret));
        Ok(())
    }

    fn delete(&self, id: &str) -> Result<(), KeyError> {
        let mut keys = self
            .keys
            .lock()
            .map_err(|_| KeyError::Failed("poisoned".into()))?;
        keys.remove(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_never_prints() {
        let s = Secret::new("sk-test-FAKE");
        assert!(!format!("{s:?}").contains("FAKE"));
        assert_eq!(s.expose(), "sk-test-FAKE");
    }

    #[test]
    fn the_memory_store_keeps_and_forgets() {
        let store = MemoryKeyStore::new();
        assert_eq!(store.get("a").unwrap(), None);
        store.set("a", "sk-test-FAKE").unwrap();
        assert_eq!(store.get("a").unwrap().unwrap().expose(), "sk-test-FAKE");
        store.delete("a").unwrap();
        store.delete("a").unwrap();
        assert_eq!(store.get("a").unwrap(), None);
    }
}
