//! Starts every command that a session causes: the user's checks and the shell.
//! Limits on what such commands may do belong here.
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

pub const INTERVAL: Duration = Duration::from_millis(50);
/// What a command may print before it is stopped, so that it cannot fill the disk.
const MAX_LOG: u64 = 256 * 1024 * 1024;

pub struct Output {
    /// The error says why the command was stopped.
    pub status: Result<ExitStatus, String>,
    /// What it printed, without the middle if that is long.
    pub text: String,
}

/// End everything that a command started. What it started in a session of its
/// own stays.
fn stop(child: &mut Child) -> Option<ExitStatus> {
    #[cfg(unix)]
    if let Some(group) = rustix::process::Pid::from_raw(child.id() as i32) {
        // The child is not reaped yet, so its ID still belongs to it.
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    }
    let _ = child.kill();
    child.wait().ok()
}

/// Whether the command ended. It is not reaped, so that its group can be stopped.
#[cfg(unix)]
fn ended(child: &mut Child) -> std::io::Result<bool> {
    use rustix::process::{Pid, WaitId, WaitIdOptions, waitid};
    let pid = Pid::from_raw(child.id() as i32).expect("a child has an ID");
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    Ok(waitid(WaitId::Pid(pid), options)?.is_some())
}

#[cfg(not(unix))]
fn ended(child: &mut Child) -> std::io::Result<bool> {
    Ok(child.try_wait()?.is_some())
}

/// Run a command until it ends, and end what it left running. `log` holds its
/// output meanwhile. `keep` is how many bytes of the start and the end to return.
pub fn execute(
    command: Command,
    log: &Path,
    keep: (usize, usize),
    timeout: Duration,
    cancelled: &dyn Fn() -> bool,
) -> Result<Output, String> {
    let result = execute_into(log, command, keep, timeout, cancelled);
    let _ = fs::remove_file(log);
    result
}

fn execute_into(
    log: &Path,
    mut command: Command,
    keep: (usize, usize),
    timeout: Duration,
    cancelled: &dyn Fn() -> bool,
) -> Result<Output, String> {
    let failed = |error: std::io::Error| error.to_string();
    let output = File::create(log).map_err(failed)?;
    let printed = File::open(log).map_err(failed)?;
    command
        .stdin(Stdio::null())
        .stdout(output.try_clone().map_err(failed)?)
        .stderr(output);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .spawn()
        .map_err(|error| format!("{}: {error}", command.get_program().display()))?;
    let deadline = Instant::now() + timeout;
    let status = loop {
        if ended(&mut child).map_err(failed)? {
            break Ok(stop(&mut child).ok_or("its result is unknown")?);
        }
        let reason = if cancelled() {
            "stopped before it finished".into()
        } else if Instant::now() > deadline {
            format!("it took longer than {} minutes", timeout.as_secs() / 60)
        } else if printed.metadata().map_err(failed)?.len() > MAX_LOG {
            format!("it printed more than {} MiB", MAX_LOG >> 20)
        } else {
            thread::sleep(INTERVAL);
            continue;
        };
        stop(&mut child);
        break Err(reason);
    };
    let text = excerpt(printed, keep).map_err(failed)?;
    Ok(Output { status, text })
}

fn excerpt(mut file: File, (first, last): (usize, usize)) -> std::io::Result<String> {
    let length = file.metadata()?.len();
    let mut start = Vec::new();
    if length <= (first + last) as u64 {
        file.read_to_end(&mut start)?;
        return Ok(String::from_utf8_lossy(&start).trim().into());
    }
    file.by_ref().take(first as u64).read_to_end(&mut start)?;
    file.seek(SeekFrom::Start(length - last as u64))?;
    let mut end = Vec::new();
    file.take(last as u64).read_to_end(&mut end)?;
    // The cuts may be inside a character.
    let start = String::from_utf8_lossy(&start);
    let end = String::from_utf8_lossy(&end);
    let left_out = length - (first + last) as u64;
    Ok(format!(
        "{}\n[{left_out} bytes left out]\n{}",
        start.trim(),
        end.trim_start_matches('\u{fffd}').trim()
    )
    .trim_start()
    .into())
}
