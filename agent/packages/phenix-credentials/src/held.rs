//! A slot that several processes of one user share.
use crate::{SecretError, SecretSource, SecretStore};
use std::{fs::File, path::PathBuf};
use zeroize::Zeroizing;

/// Adds a lock file to a store that has no lock of its own. The operating
/// system releases the lock when its process ends.
pub struct HeldSecret<S> {
    store: S,
    lock: PathBuf,
}

impl<S> HeldSecret<S> {
    /// `lock` is created on first use, in a private directory of the host.
    pub fn new(store: S, lock: impl Into<PathBuf>) -> Self {
        Self {
            store,
            lock: lock.into(),
        }
    }
}

impl<S: SecretStore> SecretSource for HeldSecret<S> {
    fn load(&self) -> Result<Zeroizing<String>, SecretError> {
        self.store.load()
    }
}

impl<S: SecretStore> SecretStore for HeldSecret<S> {
    fn lookup(&self) -> Result<Option<Zeroizing<String>>, SecretError> {
        self.store.lookup()
    }

    fn save(&self, secret: Zeroizing<String>) -> Result<(), SecretError> {
        self.store.save(secret)
    }

    fn clear(&self) -> Result<(), SecretError> {
        self.store.clear()
    }

    fn unlock(&self) -> Result<(), SecretError> {
        self.store.unlock()
    }

    fn hold(&self) -> Result<Option<File>, SecretError> {
        let mut options = File::options();
        options.create(true).truncate(false).write(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options
            .open(&self.lock)
            .and_then(|file| file.lock().map(|()| file))
            .map_err(|_| SecretError::Unavailable)?;
        Ok(Some(file))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MemorySecret;

    #[test]
    fn a_held_slot_is_locked_until_the_result_is_dropped() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("slot.lock");
        let slot = HeldSecret::new(MemorySecret::new(Zeroizing::new("key".into())), &path);
        let held = slot.hold().unwrap();
        let other = File::open(&path).unwrap();
        assert!(other.try_lock().is_err());
        assert_eq!(slot.load().unwrap().as_str(), "key");
        drop(held);
        other.try_lock().unwrap();
    }
}
