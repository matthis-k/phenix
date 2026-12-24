//! Pictures out of a PipeWire stream.

use std::os::fd::OwnedFd;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdout, Command};
use tokio::time::{timeout, Instant};

/// The first picture may need the person's screen to change.
const FIRST: Duration = Duration::from_secs(10);
/// Without a change for this long, animations count as finished.
const QUIET: Duration = Duration::from_millis(250);
/// A clock or video never stops, so do not wait for it longer than this.
const RESTLESS: Duration = Duration::from_secs(2);

/// One stream for as long as something is shared. It sends a picture only when
/// something changed, so whoever connects a second time may get none. GStreamer
/// keeps the newest until it is read, so an idle agent costs nothing.
pub struct Video {
    process: Child,
    output: ChildStdout,
    /// What arrived of the next pictures, as PNG one after the other.
    arrived: Vec<u8>,
    last: Option<Vec<u8>>,
}

fn gstreamer(pipeline: &[&str]) -> Command {
    let mut command = Command::new("gst-launch-1.0");
    command
        .arg("--quiet")
        .args(pipeline)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .kill_on_drop(true);
    command
}

impl Video {
    pub fn open(remote: &OwnedFd, node: u32) -> Result<Self, String> {
        let remote = remote.try_clone().map_err(|e| format!("PipeWire: {e}"))?;
        let mut process = gstreamer(&[
            "pipewiresrc",
            "fd=0",
            &format!("path={node}"),
            "always-copy=true",
            "!",
            // Nobody watches this as a video, so spare the graphics card.
            "video/x-raw,framerate=0/1,max-framerate=[1/1,10/1]",
            "!",
            "queue",
            "leaky=downstream",
            "max-size-buffers=1",
            "!",
            "videoconvert",
            "!",
            "video/x-raw,format=RGB",
            "!",
            "pngenc",
            "compression-level=1",
            "!",
            "fdsink",
            "fd=1",
            "sync=false",
        ])
        .stdin(Stdio::from(remote))
        .spawn()
        .map_err(|e| format!("cannot start gst-launch-1.0: {e}"))?;
        let output = process.stdout.take().ok_or("gst-launch-1.0 has no output")?;
        Ok(Self {
            process,
            output,
            arrived: vec![],
            last: None,
        })
    }

    async fn frame(&mut self) -> Result<Vec<u8>, String> {
        loop {
            if let Some(end) = end_of_png(&self.arrived) {
                let rest = self.arrived.split_off(end);
                return Ok(std::mem::replace(&mut self.arrived, rest));
            }
            // Cancelled between two reads, the next call goes on from here.
            match self.output.read_buf(&mut self.arrived).await {
                Ok(0) => return Err("the shared picture ended".into()),
                Ok(_) => {}
                Err(e) => return Err(format!("the shared picture ended: {e}")),
            }
        }
    }

    /// Wait until the picture stops changing.
    async fn settle(&mut self) -> Result<(), String> {
        let start = Instant::now();
        let mut changed = start;
        loop {
            let patience = if self.last.is_some() { QUIET } else { FIRST };
            match timeout(patience, self.frame()).await {
                Ok(frame) => {
                    let frame = Some(frame?);
                    if frame != self.last {
                        self.last = frame;
                        changed = Instant::now();
                    }
                }
                Err(_) if self.last.is_some() => return Ok(()),
                Err(_) => return Err("the shared window or area sends no picture; it may be hidden".into()),
            }
            if changed.elapsed() >= QUIET || start.elapsed() >= RESTLESS {
                return Ok(());
            }
        }
    }

    /// The picture as it is now, as PNG of this size.
    pub async fn picture(&mut self, size: (u32, u32)) -> Result<Vec<u8>, String> {
        let start = Instant::now();
        loop {
            self.settle().await?;
            let last = self.last.as_deref().unwrap_or_default();
            let sent = size_of_png(last).ok_or("the shared picture is unreadable")?;
            if sent == size {
                return Ok(last.to_vec());
            }
            // Just after a window was resized, the picture is still the old one.
            if have_same_shape(sent, size) || start.elapsed() >= RESTLESS {
                return scaled(last, size).await;
            }
        }
    }

    pub async fn close(mut self) {
        let _ = self.process.kill().await;
    }
}

/// Where the first PNG in the data ends, if all of it is there.
fn end_of_png(data: &[u8]) -> Option<usize> {
    const SIGNATURE: usize = 8;
    // The length before a chunk's name, and the checksum after its content.
    const FRAME: usize = 12;
    let mut at = SIGNATURE;
    loop {
        let head = data.get(at..at + 8)?;
        let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        at += length + FRAME;
        if &head[4..] == b"IEND" {
            return (at <= data.len()).then_some(at);
        }
    }
}

fn size_of_png(data: &[u8]) -> Option<(u32, u32)> {
    let number = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?));
    Some((number(16)?, number(20)?))
}

/// The same up to rounding, as on a scaled screen.
fn have_same_shape(a: (u32, u32), b: (u32, u32)) -> bool {
    let (one, other) = (f64::from(a.0) * f64::from(b.1), f64::from(a.1) * f64::from(b.0));
    (one - other).abs() <= 0.01 * one.max(other)
}

async fn scaled(png: &[u8], size: (u32, u32)) -> Result<Vec<u8>, String> {
    let failed = |e: std::io::Error| format!("cannot scale the picture: {e}");
    let mut process = gstreamer(&[
        "fdsrc",
        "fd=0",
        "!",
        "pngdec",
        "!",
        "videoconvert",
        "!",
        "videoscale",
        "add-borders=false",
        "!",
        &format!(
            "video/x-raw,format=RGB,width={},height={},pixel-aspect-ratio=1/1",
            size.0, size.1
        ),
        "!",
        "pngenc",
        "!",
        "fdsink",
        "fd=1",
    ])
    .stdin(Stdio::piped())
    .spawn()
    .map_err(failed)?;
    let mut input = process.stdin.take().ok_or("cannot scale the picture")?;
    let write = async {
        let written = input.write_all(png).await;
        drop(input);
        written
    };
    let (written, output) = tokio::join!(write, process.wait_with_output());
    written.map_err(failed)?;
    let output = output.map_err(failed)?.stdout;
    match size_of_png(&output) {
        Some(got) if got == size => Ok(output),
        _ => Err("cannot scale the picture".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(size: (u32, u32), content: &[u8]) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let header = [size.0.to_be_bytes(), size.1.to_be_bytes()].concat();
        for (name, data) in [(b"IHDR", &header[..]), (b"IDAT", content), (b"IEND", &[])] {
            out.extend((data.len() as u32).to_be_bytes());
            out.extend(name);
            out.extend(data);
            out.extend([0; 4]);
        }
        out
    }

    #[test]
    fn finds_where_a_picture_ends() {
        // The name of the last chunk may also be in the content.
        let first = png((300, 200), b"IEND");
        assert_eq!(size_of_png(&first), Some((300, 200)));
        let both = [first.clone(), png((3, 2), b"")].concat();
        assert_eq!(end_of_png(&both), Some(first.len()));
        for length in 0..first.len() {
            assert_eq!(end_of_png(&first[..length]), None, "{length}");
        }
    }

    #[test]
    fn a_scaled_screen_keeps_its_shape() {
        assert!(have_same_shape((2880, 1800), (1920, 1200)));
        assert!(have_same_shape((920, 1137), (613, 758)));
        assert!(!have_same_shape((613, 758), (1238, 758)));
    }
}
