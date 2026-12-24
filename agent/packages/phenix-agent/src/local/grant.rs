//! Files and directories that the host opens for the user.
use std::{fs::File, io, path::Path};

/// Validate the same opened object that the tool will use. An explicit file
/// alias may follow a symlink; a workspace root may not.
pub fn open_grant(path: &Path, directory: bool) -> io::Result<File> {
    #[cfg(unix)]
    let file = {
        use rustix::fs::{Mode, OFlags, open};
        let mut flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NONBLOCK;
        if directory {
            flags |= OFlags::DIRECTORY | OFlags::NOFOLLOW;
        }
        File::from(open(path, flags, Mode::empty())?)
    };
    #[cfg(not(unix))]
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if directory && !metadata.is_dir() {
        return Err(io::Error::other("workspace root must be a directory"));
    }
    if !directory && !metadata.is_file() {
        return Err(io::Error::other("file grant must target a regular file"));
    }
    Ok(file)
}

/// Identifies a file or directory across renames, without its path.
#[cfg(unix)]
pub fn object_key(metadata: &std::fs::Metadata) -> String {
    use std::os::unix::fs::MetadataExt;
    format!("file:{}:{}", metadata.dev(), metadata.ino())
}

#[cfg(not(unix))]
pub fn path_key(path: &Path) -> io::Result<String> {
    Ok(format!(
        "path:{}",
        path.canonicalize()?
            .to_str()
            .ok_or_else(|| io::Error::other("non-UTF8 grant path"))?
    ))
}

/// Identifies an open file or directory across renames, without its path.
pub fn file_key(file: &File, _path: &Path) -> io::Result<String> {
    #[cfg(unix)]
    {
        Ok(object_key(&file.metadata()?))
    }
    #[cfg(not(unix))]
    {
        let _ = file;
        path_key(_path)
    }
}
