//! Pictures that only the person wants to see. The agent gets their path, which
//! costs it no more than the text.

use serde_json::json;
use std::fs::Permissions;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use tempfile::{Builder, TempDir};

/// A folder that only this user can open. It is gone when this is dropped.
#[derive(Default)]
pub struct Saved {
    folder: Option<TempDir>,
}

fn folder() -> std::io::Result<TempDir> {
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let base = run.filter(|run| run.is_dir()).unwrap_or_else(std::env::temp_dir);
    Builder::new()
        .prefix("phenix-pictures-")
        .permissions(Permissions::from_mode(0o700))
        .tempdir_in(base)
}

impl Saved {
    fn write(&mut self, png: &[u8]) -> std::io::Result<PathBuf> {
        let folder = match self.folder.take() {
            Some(folder) => folder,
            None => folder()?,
        };
        let folder = self.folder.insert(folder);
        // Only this user can read what `tempfile` makes.
        let mut file = Builder::new().prefix("look-").suffix(".png").tempfile_in(folder)?;
        file.write_all(png)?;
        Ok(file.into_temp_path().keep()?)
    }

    /// Keep a picture. Returns where it is and its size, as JSON.
    pub fn add(&mut self, png: &[u8]) -> Result<String, String> {
        let path = self.write(png).map_err(|e| format!("cannot save the picture: {e}"))?;
        // A PNG begins with its width and height, after a signature and a chunk header.
        let number = |at: usize| {
            let bytes = png.get(at..at + 4)?;
            Some(u32::from_be_bytes(bytes.try_into().ok()?))
        };
        Ok(json!({"path": path, "size": (number(16), number(20)), "bytes": png.len()}).to_string())
    }
}
