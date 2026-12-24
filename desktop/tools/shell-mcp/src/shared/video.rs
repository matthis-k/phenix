//! Pictures out of a PipeWire stream.

use std::os::fd::OwnedFd;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, ChildStdout, Command};
use tokio::time::{timeout, Instant};

/// The first picture may need the person's screen to change.
const FIRST: Duration = Duration::from_secs(10);
/// Without a change for this long, animations count as finished.
const QUIET: Duration = Duration::from_millis(250);
/// A clock or video never stops, so do not wait for it longer than this.
const RESTLESS: Duration = Duration::from_secs(2);
/// Red, green, blue and nothing.
const PIXEL: usize = 4;

/// The stream sends a picture when something changed. GStreamer keeps only the
/// newest until it is read, so an idle agent costs nothing.
pub struct Video {
    size: (u32, u32),
    process: Child,
    output: ChildStdout,
    /// The picture that is arriving, and how much of it has.
    next: Vec<u8>,
    filled: usize,
    last: Option<Vec<u8>>,
}

impl Video {
    pub fn open(remote: &OwnedFd, node: u32, size: (u32, u32)) -> Result<Self, String> {
        let remote = remote.try_clone().map_err(|e| format!("PipeWire: {e}"))?;
        let format = format!("video/x-raw,format=RGBx,width={},height={}", size.0, size.1);
        let pipeline = [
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
            "videoscale",
            "add-borders=false",
            "!",
            &format,
            "!",
            "fdsink",
            "fd=1",
            "sync=false",
        ]
        .map(str::to_owned);
        let mut process = Command::new("gst-launch-1.0")
            .arg("--quiet")
            .args(pipeline)
            .stdin(Stdio::from(remote))
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("cannot start gst-launch-1.0: {e}"))?;
        let output = process.stdout.take().ok_or("gst-launch-1.0 has no output")?;
        Ok(Self {
            size,
            process,
            output,
            next: vec![0; size.0 as usize * size.1 as usize * PIXEL],
            filled: 0,
            last: None,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    async fn frame(&mut self) -> Result<Vec<u8>, String> {
        while self.filled < self.next.len() {
            // Cancelled between two reads, the next call goes on from here.
            match self.output.read(&mut self.next[self.filled..]).await {
                Ok(0) => return Err("the shared picture ended".into()),
                Ok(count) => self.filled += count,
                Err(e) => return Err(format!("the shared picture ended: {e}")),
            }
        }
        self.filled = 0;
        let empty = vec![0; self.next.len()];
        Ok(std::mem::replace(&mut self.next, empty))
    }

    /// Wait until the picture stops changing.
    pub async fn settle(&mut self) -> Result<(), String> {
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

    /// The picture as it is now, as PNG.
    pub async fn picture(&mut self) -> Result<Vec<u8>, String> {
        self.settle().await?;
        let pixels = self.last.as_deref().unwrap_or_default().chunks_exact(PIXEL);
        let colors: Vec<u8> = pixels.flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect();
        encode(self.size, &colors).map_err(|e| format!("no picture: {e}"))
    }

    pub async fn close(mut self) {
        let _ = self.process.kill().await;
    }
}

fn encode((width, height): (u32, u32), colors: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let mut out = vec![];
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.write_header()?.write_image_data(colors)?;
    Ok(out)
}
