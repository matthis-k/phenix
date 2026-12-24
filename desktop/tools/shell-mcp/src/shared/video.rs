//! Pictures out of a PipeWire stream.

use gstreamer::prelude::*;
use gstreamer::{Buffer, ClockTime, MessageType, MessageView, Pipeline, State};
use gstreamer_app::{AppSink, AppSrc};
use std::os::fd::{AsRawFd, OwnedFd};
use std::time::Duration;
use tokio::task::spawn_blocking;
use tokio::time::{sleep, Instant};

/// How long to wait for the first picture before asking for it again. It grows
/// for slow computers.
const FIRST: [Duration; 3] = [Duration::from_secs(2), Duration::from_secs(4), Duration::from_secs(8)];
/// Hyprland sends a picture of something that does not move only to a new
/// viewer, and forgets viewers half a second after the last picture.
const FORGOTTEN: Duration = Duration::from_millis(700);
/// Without a change for this long, animations count as finished.
const QUIET: Duration = Duration::from_millis(250);
/// A clock or video never stops, so do not wait for it longer than this.
const RESTLESS: Duration = Duration::from_secs(2);
const SCALING: Duration = Duration::from_secs(20);
const ENDED: &str = "the shared picture ended";

/// Makes PNG pictures until it is dropped.
struct Pictures {
    pipeline: Pipeline,
    output: AppSink,
}

impl Pictures {
    fn new(description: &str) -> Result<Self, String> {
        let failed = |e: &dyn std::fmt::Display| format!("GStreamer: {e}");
        gstreamer::init().map_err(|e| failed(&e))?;
        // One picture waits until it is read, so an idle agent costs nothing.
        let description = format!("{description} ! appsink name=out sync=false max-buffers=1");
        let pipeline = gstreamer::parse::launch(&description)
            .map_err(|e| failed(&e))?
            .downcast::<Pipeline>()
            .map_err(|_| failed(&"no pipeline"))?;
        let output = pipeline
            .by_name("out")
            .and_then(|out| out.downcast().ok())
            .ok_or_else(|| failed(&"no output"))?;
        Ok(Self { pipeline, output })
    }

    async fn switch(&self, state: State) -> Result<(), String> {
        let pipeline = self.pipeline.clone();
        // Connecting to PipeWire blocks.
        match spawn_blocking(move || pipeline.set_state(state)).await {
            Ok(Ok(_)) => Ok(()),
            _ => Err(self.problem().unwrap_or_else(|| ENDED.into())),
        }
    }

    /// Nothing if none arrives in time.
    async fn next(&self, patience: Duration) -> Result<Option<Vec<u8>>, String> {
        let output = self.output.clone();
        let patience = ClockTime::try_from(patience).ok();
        let sample = spawn_blocking(move || output.try_pull_sample(patience))
            .await
            .map_err(|e| e.to_string())?;
        let Some(sample) = sample else {
            // A stream that broke does not always end.
            return match self.problem() {
                Some(problem) => Err(problem),
                None if self.output.is_eos() => Err(ENDED.into()),
                None => Ok(None),
            };
        };
        let picture = sample.buffer().and_then(|buffer| buffer.map_readable().ok());
        let picture = picture.ok_or("the shared picture is unreadable")?;
        Ok(Some(picture.to_vec()))
    }

    fn problem(&self) -> Option<String> {
        let message = self.pipeline.bus()?.pop_filtered(&[MessageType::Error])?;
        match message.view() {
            MessageView::Error(e) => Some(format!("{ENDED}: {}", e.error())),
            _ => None,
        }
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(State::Null);
    }
}

/// One stream for as long as something is shared. It sends a picture only when
/// something changed.
pub struct Video {
    pictures: Pictures,
    last: Vec<u8>,
    /// GStreamer uses it.
    _remote: OwnedFd,
}

impl Video {
    pub async fn open(remote: OwnedFd, node: u32) -> Result<Self, String> {
        // Nobody watches this as a video, so spare the graphics card.
        let pictures = Pictures::new(&format!(
            "pipewiresrc fd={} path={node} always-copy=true \
             ! video/x-raw,framerate=0/1,max-framerate=[1/1,10/1] \
             ! queue leaky=downstream max-size-buffers=1 \
             ! videoconvert ! video/x-raw,format=RGB ! pngenc compression-level=1",
            remote.as_raw_fd()
        ))?;
        for patience in FIRST {
            // GStreamer starts a stream, pauses it and starts it again. Without
            // time in between, Hyprland may count the first picture as sent
            // although the pause lost it.
            pictures.switch(State::Paused).await?;
            sleep(FORGOTTEN).await;
            pictures.switch(State::Playing).await?;
            if let Some(last) = pictures.next(patience).await? {
                return Ok(Self {
                    pictures,
                    last,
                    _remote: remote,
                });
            }
        }
        Err("the shared window or area sends no picture; it may be hidden".into())
    }

    /// Wait until the picture stops changing.
    async fn settle(&mut self) -> Result<(), String> {
        let start = Instant::now();
        let mut changed = start;
        while let Some(picture) = self.pictures.next(QUIET).await? {
            if picture != self.last {
                self.last = picture;
                changed = Instant::now();
            }
            if changed.elapsed() >= QUIET || start.elapsed() >= RESTLESS {
                break;
            }
        }
        Ok(())
    }

    /// The picture as it is now, as PNG of this size.
    pub async fn picture(&mut self, size: (u32, u32)) -> Result<Vec<u8>, String> {
        let start = Instant::now();
        loop {
            self.settle().await?;
            let sent = size_of_png(&self.last).ok_or("the shared picture is unreadable")?;
            if sent == size {
                return Ok(self.last.clone());
            }
            // Just after a window was resized, the picture is still the old one.
            if have_same_shape(sent, size) || start.elapsed() >= RESTLESS {
                return scaled(&self.last, size).await;
            }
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

async fn scaled(png: &[u8], (width, height): (u32, u32)) -> Result<Vec<u8>, String> {
    let failed = || "cannot scale the picture".to_string();
    let pictures = Pictures::new(&format!(
        "appsrc name=in caps=image/png ! pngdec ! videoconvert ! videoscale add-borders=false \
         ! video/x-raw,format=RGB,width={width},height={height},pixel-aspect-ratio=1/1 ! pngenc"
    ))?;
    let input = pictures.pipeline.by_name("in").ok_or_else(failed)?;
    let input = input.downcast::<AppSrc>().map_err(|_| failed())?;
    pictures.switch(State::Playing).await?;
    input
        .push_buffer(Buffer::from_slice(png.to_vec()))
        .map_err(|_| failed())?;
    input.end_of_stream().map_err(|_| failed())?;
    let output = pictures.next(SCALING).await?.ok_or_else(failed)?;
    match size_of_png(&output) {
        Some(got) if got == (width, height) => Ok(output),
        _ => Err(failed()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scaled_screen_keeps_its_shape() {
        assert!(have_same_shape((2880, 1800), (1920, 1200)));
        assert!(have_same_shape((920, 1137), (613, 758)));
        assert!(!have_same_shape((613, 758), (1238, 758)));
    }
}
