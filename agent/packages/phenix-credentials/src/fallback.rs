//! One credential slot across an optional backend and one that is always there.
use crate::{SecretError, SecretSource, SecretStore};
use zeroize::Zeroizing;

/// Uses `fallback` only where `preferred` reports [`SecretError::NoBackend`].
/// A locked or failing preferred backend is an error, so a secret never moves
/// to the weaker store because of a temporary problem.
///
/// A value in `fallback` is newer than one in `preferred`, because every
/// successful write to `preferred` clears `fallback`. A secret therefore moves
/// to `preferred` with the first write after that backend appears. Until then it
/// is updated where it is: a renewed token must not get lost.
pub struct FallbackSecret<P, F> {
    preferred: P,
    fallback: F,
}

impl<P, F> FallbackSecret<P, F> {
    pub fn new(preferred: P, fallback: F) -> Self {
        Self {
            preferred,
            fallback,
        }
    }
}

impl<P: SecretStore, F: SecretStore> SecretSource for FallbackSecret<P, F> {
    fn load(&self) -> Result<Zeroizing<String>, SecretError> {
        self.lookup()?.ok_or(SecretError::Unavailable)
    }
}

impl<P: SecretStore, F: SecretStore> SecretStore for FallbackSecret<P, F> {
    fn lookup(&self) -> Result<Option<Zeroizing<String>>, SecretError> {
        if let Some(secret) = self.fallback.lookup()? {
            return Ok(Some(secret));
        }
        match self.preferred.lookup() {
            Err(SecretError::NoBackend) => Ok(None),
            result => result,
        }
    }

    fn save(&self, secret: Zeroizing<String>) -> Result<(), SecretError> {
        match self.preferred.save(secret.clone()) {
            Ok(()) => self.fallback.clear(),
            Err(SecretError::NoBackend) => self.fallback.save(secret),
            Err(SecretError::Unavailable | SecretError::Locked)
                if self.fallback.lookup()?.is_some() =>
            {
                self.fallback.save(secret)
            }
            Err(error) => Err(error),
        }
    }

    /// A secret in `fallback` is read there, so nothing has to be opened for it.
    fn unlock(&self) -> Result<(), SecretError> {
        if self.fallback.lookup()?.is_some() {
            return Ok(());
        }
        self.preferred.unlock()
    }

    /// Clears both. A copy in a backend that is not present now stays there.
    fn clear(&self) -> Result<(), SecretError> {
        self.fallback.clear()?;
        match self.preferred.clear() {
            Err(SecretError::NoBackend) => Ok(()),
            result => result,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// An injected failure and the stored value.
    type State = (Option<SecretError>, Option<String>);

    #[derive(Clone, Default)]
    struct Store(Arc<Mutex<State>>);

    impl Store {
        fn fail(&self, error: impl Into<Option<SecretError>>) {
            self.0.lock().unwrap().0 = error.into();
        }

        fn value(&self) -> Option<String> {
            self.0.lock().unwrap().1.clone()
        }

        fn access(&self) -> Result<std::sync::MutexGuard<'_, State>, SecretError> {
            let state = self.0.lock().unwrap();
            state.0.map_or(Ok(state), Err)
        }
    }

    impl SecretSource for Store {
        fn load(&self) -> Result<Zeroizing<String>, SecretError> {
            self.lookup()?.ok_or(SecretError::Unavailable)
        }
    }

    impl SecretStore for Store {
        fn lookup(&self) -> Result<Option<Zeroizing<String>>, SecretError> {
            Ok(self.access()?.1.clone().map(Zeroizing::new))
        }
        fn save(&self, secret: Zeroizing<String>) -> Result<(), SecretError> {
            self.access()?.1 = Some(secret.to_string());
            Ok(())
        }
        fn clear(&self) -> Result<(), SecretError> {
            self.access()?.1 = None;
            Ok(())
        }
    }

    fn secret(value: &str) -> Zeroizing<String> {
        Zeroizing::new(value.into())
    }

    #[test]
    fn a_secret_moves_to_the_preferred_backend_once_it_exists() {
        let (keyring, file) = (Store::default(), Store::default());
        let slot = FallbackSecret::new(keyring.clone(), file.clone());
        keyring.fail(SecretError::NoBackend);
        assert!(slot.lookup().unwrap().is_none());
        slot.save(secret("first")).unwrap();
        assert_eq!(file.value().as_deref(), Some("first"));

        keyring.fail(None);
        assert_eq!(slot.load().unwrap().as_str(), "first");
        slot.save(secret("second")).unwrap();
        assert_eq!(
            (keyring.value().as_deref(), file.value()),
            (Some("second"), None)
        );
        assert_eq!(slot.load().unwrap().as_str(), "second");

        // Saved while the backend is gone: newer than the copy it still holds.
        keyring.fail(SecretError::NoBackend);
        slot.save(secret("third")).unwrap();
        keyring.fail(None);
        assert_eq!(slot.load().unwrap().as_str(), "third");
        slot.clear().unwrap();
        assert!(slot.lookup().unwrap().is_none());
    }

    #[test]
    fn a_locked_backend_never_falls_back() {
        let (keyring, file) = (Store::default(), Store::default());
        let slot = FallbackSecret::new(keyring.clone(), file.clone());
        keyring.fail(SecretError::Unavailable);
        assert_eq!(slot.lookup().err(), Some(SecretError::Unavailable));
        assert!(slot.save(secret("key")).is_err());
        assert!(slot.clear().is_err());
        assert_eq!(file.value(), None);
    }

    #[test]
    fn a_locked_backend_does_not_lose_the_update_of_a_secret_that_is_not_in_it() {
        let (keyring, file) = (Store::default(), Store::default());
        let slot = FallbackSecret::new(keyring.clone(), file.clone());
        file.save(secret("old token")).unwrap();
        keyring.fail(SecretError::Unavailable);
        slot.save(secret("new token")).unwrap();
        assert_eq!(slot.load().unwrap().as_str(), "new token");

        keyring.fail(None);
        slot.save(secret("newer token")).unwrap();
        assert_eq!(keyring.value().as_deref(), Some("newer token"));
        assert_eq!(file.value(), None);
    }
}
