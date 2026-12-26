//! Files of the launcher's project in chats whose model the user chooses. No
//! provider is known when `run` starts, so each use asks the user first.
use phenix_agent::harness::Environment;
use phenix_plugin::PluginSet;
use phenix_sessions::{FileAccess, FileTools, Grants, ToolApproval};
use std::{error::Error, fs::File, io};

/// The environment of the tools that ask.
pub const PROJECT: &str = "project";

/// The project directory that the options grant.
#[cfg(target_os = "linux")]
pub fn directory(grants: &Grants) -> io::Result<File> {
    use std::os::unix::fs::MetadataExt;
    let root = grants
        .only_directory()
        .ok_or_else(|| {
            io::Error::other(
                "without --provider, the only tool option is --workspace: each chat chooses its provider, and only reads can ask first",
            )
        })?
        .try_clone()?;
    let granted = root.metadata()?;
    let cwd = std::fs::metadata(".")?;
    if (granted.dev(), granted.ino()) != (cwd.dev(), cwd.ino()) {
        return Err(io::Error::other(
            "--workspace differs from the directory in which the program started",
        ));
    }
    Ok(root)
}

#[cfg(not(target_os = "linux"))]
pub fn directory(_: &Grants) -> io::Result<File> {
    Err(io::Error::other("project reads require Linux openat2"))
}

/// Tools that read the project. `destination` tells the user who gets the text.
pub fn tools(
    plugins: &PluginSet,
    root: &File,
    destination: &str,
) -> Result<(Environment, ToolApproval), Box<dyn Error + Send + Sync>> {
    let path = std::env::current_dir()?;
    let approval = ToolApproval::new(PROJECT, format!("{destination} · root {path:?}"));
    let access = FileAccess::ApprovedRead(approval.clone());
    let tools = FileTools::find(plugins)?.add(Environment::new(), root, access)?;
    Ok((tools, approval))
}

#[test]
#[cfg(target_os = "linux")]
fn only_reads_in_the_launch_directory_are_accepted() {
    let path = std::env::current_dir().unwrap();
    let here = path.to_str().unwrap();
    let parent = path.parent().unwrap().to_str().unwrap();
    let file = format!("other={here}/Cargo.toml");
    let accepts = |options: &[&str]| directory(&crate::fixture_grants(options)).is_ok();
    assert!(!accepts(&[]));
    assert!(!accepts(&["--workspace-write", here]));
    assert!(!accepts(&["--workspace", parent]));
    assert!(!accepts(&["--workspace", here, "--file", &file]));
    assert!(!accepts(&[
        "--workspace",
        here,
        "--command",
        r#"check=["true"]"#
    ]));
    assert!(accepts(&["--workspace", here]));
}
