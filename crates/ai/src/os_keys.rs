//! The operating system's own key store: Credential Manager on Windows, the Keychain on macOS.
//!
//! A key is an entry of the service `atomik-rack` whose account is the key's name
//! (`provider:anthropic`). The entry holds the key as its password; nothing else about it is kept
//! anywhere. On a system with no store the program can use (Linux, for now: the pure-Rust Secret
//! Service client does not pass the dependency policy's advisory check, and the one that links
//! libdbus is not used), [`default_key_store`] hands back the [`MemoryKeyStore`], whose keys last
//! until the program ends, and says so in [`KeyStoreChoice::note`] for the settings to show.

use crate::keys::{KeyError, KeyStore, MemoryKeyStore, Secret};
use keyring_core::api::CredentialStore;
use std::sync::Arc;

/// The service name of every entry.
pub const SERVICE: &str = "atomik-rack";

/// A [`KeyStore`] over a `keyring-core` credential store.
pub struct KeyringStore {
    store: Arc<CredentialStore>,
}

impl std::fmt::Debug for KeyringStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyringStore").finish_non_exhaustive()
    }
}

impl KeyringStore {
    /// A key store over `store`.
    pub fn new(store: Arc<CredentialStore>) -> Self {
        Self { store }
    }

    fn entry(&self, id: &str) -> Result<keyring_core::Entry, KeyError> {
        self.store.build(SERVICE, id, None).map_err(|e| failed(&e))
    }
}

/// An error in words, without anything the store may have attached to it (a password that could
/// not be decoded travels inside `BadEncoding`: it must not reach a log).
fn failed(e: &keyring_core::Error) -> KeyError {
    use keyring_core::Error;
    match e {
        Error::NoStorageAccess(_) => KeyError::Unavailable("the key store is locked".into()),
        Error::NoDefaultStore => KeyError::Unavailable("there is no key store".into()),
        Error::PlatformFailure(_) => KeyError::Failed("the key store reported an error".into()),
        Error::BadEncoding(_) | Error::BadDataFormat(..) => {
            KeyError::Failed("the stored key could not be read".into())
        }
        Error::TooLong(..) => KeyError::Failed("the key is too long for the key store".into()),
        _ => KeyError::Failed("the key store refused".into()),
    }
}

impl KeyStore for KeyringStore {
    fn get(&self, id: &str) -> Result<Option<Secret>, KeyError> {
        match self.entry(id)?.get_password() {
            Ok(password) => Ok(Some(Secret::new(password))),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(failed(&e)),
        }
    }

    fn set(&self, id: &str, secret: &str) -> Result<(), KeyError> {
        self.entry(id)?.set_password(secret).map_err(|e| failed(&e))
    }

    fn delete(&self, id: &str) -> Result<(), KeyError> {
        match self.entry(id)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(failed(&e)),
        }
    }
}

/// The store the program found, and what to tell the user about it.
pub struct KeyStoreChoice {
    /// The store to use.
    pub store: Arc<dyn KeyStore>,
    /// Whether keys survive the end of the program (the system's store) or not (memory).
    pub persistent: bool,
    /// What the settings say about it, in words.
    pub note: &'static str,
}

impl std::fmt::Debug for KeyStoreChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyStoreChoice")
            .field("persistent", &self.persistent)
            .field("note", &self.note)
            .finish_non_exhaustive()
    }
}

/// The note when keys are kept by the system.
pub const NOTE_SYSTEM: &str = "Keys are kept in the system's own key store.";
/// The note when they are kept in memory.
pub const NOTE_MEMORY: &str =
    "No key store is available on this system: keys are kept for this run only.";

/// The system's credential store, when this build has one and it opens.
#[cfg(windows)]
fn system_store() -> Option<Arc<CredentialStore>> {
    let store: Arc<CredentialStore> = windows_native_keyring_store::Store::new().ok()?;
    Some(store)
}

/// The system's credential store, when this build has one and it opens.
#[cfg(target_os = "macos")]
fn system_store() -> Option<Arc<CredentialStore>> {
    let store: Arc<CredentialStore> = apple_native_keyring_store::keychain::Store::new().ok()?;
    Some(store)
}

/// The system's credential store, when this build has one and it opens.
#[cfg(not(any(windows, target_os = "macos")))]
fn system_store() -> Option<Arc<CredentialStore>> {
    None
}

/// The key store of this system, or the in-memory one when there is none.
pub fn default_key_store() -> KeyStoreChoice {
    match system_store() {
        Some(store) => KeyStoreChoice {
            store: Arc::new(KeyringStore::new(store)),
            persistent: true,
            note: NOTE_SYSTEM,
        },
        None => KeyStoreChoice {
            store: Arc::new(MemoryKeyStore::new()),
            persistent: false,
            note: NOTE_MEMORY,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mock() -> KeyringStore {
        KeyringStore::new(keyring_core::mock::Store::new().unwrap())
    }

    #[test]
    fn the_adapter_keeps_and_forgets_a_key() {
        let store = mock();
        assert_eq!(store.get("provider:anthropic").unwrap(), None);
        store.set("provider:anthropic", "sk-test-FAKE").unwrap();
        assert_eq!(
            store.get("provider:anthropic").unwrap().unwrap().expose(),
            "sk-test-FAKE"
        );
        // Another name is another entry.
        assert_eq!(store.get("provider:openai").unwrap(), None);
        store.delete("provider:anthropic").unwrap();
        store.delete("provider:anthropic").unwrap();
        assert_eq!(store.get("provider:anthropic").unwrap(), None);
    }

    #[test]
    fn an_error_never_carries_the_key() {
        let e = keyring_core::Error::BadEncoding(b"sk-test-FAKE".to_vec());
        let text = format!("{}", failed(&e));
        assert!(!text.contains("FAKE"), "{text}");
        assert!(!format!("{:?}", failed(&e)).contains("FAKE"));
    }

    #[test]
    fn the_default_store_says_what_it_is() {
        let choice = default_key_store();
        assert_eq!(
            choice.note,
            if choice.persistent {
                NOTE_SYSTEM
            } else {
                NOTE_MEMORY
            }
        );
        #[cfg(not(any(windows, target_os = "macos")))]
        assert!(!choice.persistent);
    }

    /// The real store of this system: a key written, read and deleted. Ignored by default (it
    /// touches the user's Credential Manager or Keychain); run with `--ignored`.
    #[test]
    #[ignore = "uses the system's key store"]
    fn the_system_store_round_trips() {
        let choice = default_key_store();
        if !choice.persistent {
            return;
        }
        let id = "provider:atomik-test-only";
        choice.store.set(id, "sk-test-FAKE").unwrap();
        assert_eq!(
            choice.store.get(id).unwrap().unwrap().expose(),
            "sk-test-FAKE"
        );
        choice.store.delete(id).unwrap();
        assert_eq!(choice.store.get(id).unwrap(), None);
    }
}
