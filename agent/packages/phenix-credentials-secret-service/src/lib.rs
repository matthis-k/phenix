//! Linux Secret Service credential slots. No D-Bus protocol implementation
//! or fallback to plaintext files; applications explicitly opt into this crate.
#![cfg(target_os = "linux")]

use phenix_credentials::{SecretError, SecretSource, SecretStore};
use secret_service::{
    EncryptionType, Error,
    blocking::{Collection, SecretService},
};
use std::{collections::HashMap, io::ErrorKind, sync::Mutex};
use zeroize::Zeroizing;

/// A host-selected item in the default desktop keyring. Attribute values
/// identify the slot, not the secret; do not put sensitive information there.
/// Access uses an encrypted D-Bus session. Reading never asks for the keyring's
/// password but reports `Locked`. Writing needs an open keyring, so it asks and waits for the answer.
/// Without a Secret Service or a default keyring, operations return `NoBackend`.
/// The host owns the slot exclusively across processes.
pub struct KeyringSecret {
    slot: String,
    operation: Mutex<()>,
}

impl KeyringSecret {
    const MAX_BYTES: usize = 64 * 1024; // Includes signed OAuth credentials.

    pub fn new(slot: impl Into<String>) -> Result<Self, SecretError> {
        let slot = slot.into();
        if slot.is_empty()
            || slot.len() > 128
            || !slot
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        {
            return Err(SecretError::InvalidName);
        }
        Ok(Self {
            slot,
            operation: Mutex::new(()),
        })
    }

    fn attributes(&self) -> HashMap<&str, &str> {
        HashMap::from([
            ("application", "phenix"),
            ("phenix-credential-slot", self.slot.as_str()),
        ])
    }
}

fn connect() -> Result<SecretService<'static>, SecretError> {
    SecretService::connect(EncryptionType::Dh).map_err(|error| {
        // `secret-service` recognizes only some forms of absence itself.
        let absent = match &error {
            Error::Unavailable => true,
            Error::Zbus(zbus::Error::Connection(error, _)) => {
                matches!(
                    error.kind(),
                    ErrorKind::NotFound | ErrorKind::ConnectionRefused
                )
            }
            Error::Zbus(zbus::Error::MethodError(name, ..)) => {
                name.as_str() == "org.freedesktop.DBus.Error.ServiceUnknown"
            }
            _ => false,
        };
        if absent {
            SecretError::NoBackend
        } else {
            SecretError::Unavailable
        }
    })
}

fn collection<'a>(service: &'a SecretService<'a>) -> Result<Collection<'a>, SecretError> {
    service
        .get_default_collection()
        .map_err(|error| match error {
            Error::NoResult => SecretError::NoBackend,
            _ => SecretError::Unavailable,
        })
}

/// Let the desktop ask for the password if the keyring is locked.
fn unlocked<'a>(service: &'a SecretService<'a>) -> Result<Collection<'a>, SecretError> {
    let collection = collection(service)?;
    if collection
        .is_locked()
        .map_err(|_| SecretError::Unavailable)?
    {
        // Closing the password dialog leaves the keyring locked.
        collection.unlock().map_err(|_| SecretError::Locked)?;
        collection
            .ensure_unlocked()
            .map_err(|_| SecretError::Locked)?;
    }
    Ok(collection)
}

impl SecretSource for KeyringSecret {
    fn load(&self) -> Result<Zeroizing<String>, SecretError> {
        self.lookup()?.ok_or(SecretError::Unavailable)
    }
}

impl SecretStore for KeyringSecret {
    fn lookup(&self) -> Result<Option<Zeroizing<String>>, SecretError> {
        let fail = SecretError::Unavailable;
        let _operation = self.operation.lock().map_err(|_| fail)?;
        let service = connect()?;
        let collection = collection(&service)?;
        if collection.is_locked().map_err(|_| fail)? {
            // A keyring stays locked after an automatic login. If nothing was
            // ever stored in it, there is nothing to unlock it for.
            let items = collection.get_all_items().map_err(|_| fail)?;
            return if items.is_empty() {
                Ok(None)
            } else {
                Err(SecretError::Locked)
            };
        }
        let items = collection
            .search_items(self.attributes())
            .map_err(|_| fail)?;
        if items.is_empty() {
            return Ok(None);
        }
        let [item] = items.as_slice() else {
            return Err(fail);
        };
        if item.is_locked().map_err(|_| fail)? {
            return Err(SecretError::Locked);
        }
        let bytes = Zeroizing::new(item.get_secret().map_err(|_| fail)?);
        if bytes.len() > Self::MAX_BYTES {
            return Err(SecretError::TooLarge);
        }
        let value = std::str::from_utf8(&bytes).map_err(|_| SecretError::InvalidEncoding)?;
        Ok(Some(Zeroizing::new(value.to_owned())))
    }

    fn save(&self, secret: Zeroizing<String>) -> Result<(), SecretError> {
        if secret.len() > Self::MAX_BYTES {
            return Err(SecretError::TooLarge);
        }
        let fail = SecretError::Unavailable;
        let _operation = self.operation.lock().map_err(|_| fail)?;
        let service = connect()?;
        let collection = unlocked(&service)?;
        let items = collection
            .search_items(self.attributes())
            .map_err(|_| fail)?;
        match items.as_slice() {
            [] => {
                collection
                    .create_item(
                        "Phenix credential",
                        self.attributes(),
                        secret.as_bytes(),
                        true,
                        "text/plain",
                    )
                    .map_err(|_| fail)?;
            }
            [item] => {
                if item.is_locked().map_err(|_| fail)? {
                    return Err(SecretError::Locked);
                }
                item.set_secret(secret.as_bytes(), "text/plain")
                    .map_err(|_| fail)?;
            }
            _ => return Err(fail),
        }
        Ok(())
    }

    fn unlock(&self) -> Result<(), SecretError> {
        let _operation = self
            .operation
            .lock()
            .map_err(|_| SecretError::Unavailable)?;
        let opened = connect().and_then(|service| unlocked(&service).map(|_| ()));
        match opened {
            // Nothing to open. Saving says what is missing.
            Err(SecretError::NoBackend) => Ok(()),
            result => result,
        }
    }

    fn clear(&self) -> Result<(), SecretError> {
        let fail = SecretError::Unavailable;
        let _operation = self.operation.lock().map_err(|_| fail)?;
        let service = connect()?;
        let collection = unlocked(&service)?;
        let items = collection
            .search_items(self.attributes())
            .map_err(|_| fail)?;
        match items.as_slice() {
            [] => Ok(()),
            [item] => {
                if item.is_locked().map_err(|_| fail)? {
                    return Err(SecretError::Locked);
                }
                item.delete().map_err(|_| fail)
            }
            _ => Err(fail),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_construction_is_offline_and_checks_identifier() {
        for invalid in ["", "../key", "two slots", "account@example.com"] {
            assert!(KeyringSecret::new(invalid).is_err());
        }
        let slot = KeyringSecret::new("provider.account-1").unwrap();
        assert_eq!(slot.attributes()["application"], "phenix");
        assert_eq!(
            slot.attributes()["phenix-credential-slot"],
            "provider.account-1"
        );
    }

    /// Run only against an explicitly provisioned, disposable unlocked
    /// Secret Service session. Never run automatically on a user's keyring.
    #[test]
    #[ignore = "requires a disposable unlocked Secret Service"]
    fn real_keyring_roundtrip() {
        let slot = std::env::var("PHENIX_TEST_KEYRING_SLOT").unwrap();
        assert!(slot.starts_with("test-"));
        let source = KeyringSecret::new(&slot).unwrap();
        assert!(source.load().is_err());
        source.save(Zeroizing::new("fixture-one".into())).unwrap();
        let reopened = KeyringSecret::new(&slot).unwrap();
        assert_eq!(reopened.load().unwrap().as_str(), "fixture-one");
        reopened.save(Zeroizing::new("fixture-two".into())).unwrap();
        assert_eq!(source.load().unwrap().as_str(), "fixture-two");
        source.clear().unwrap();
        assert_eq!(reopened.load().err(), Some(SecretError::Unavailable));
    }
}
