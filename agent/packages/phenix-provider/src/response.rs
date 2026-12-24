//! Carries one blocking HTTP response to the agent loop. Protocol adapters
//! decode it; graph scheduling and tool dispatch stay outside.
use crate::fail;
use phenix_agent::model::{ModelOutput, ModelStream, status::ProviderStatus};
use phenix_graph::{Failure, process::Cancellation};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

type Item = Result<ModelOutput, Failure>;

/// The worker's side of a response.
pub struct Response {
    sender: SyncSender<Item>,
    cancelled: Arc<AtomicBool>,
    activation: Option<Cancellation>,
}

impl Response {
    /// Whether to abandon the transfer.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
            || self
                .activation
                .as_ref()
                .is_some_and(Cancellation::is_cancelled)
    }

    /// Show the next part of the answer.
    pub fn delta(&self, text: String) -> Result<(), Failure> {
        self.send(Ok(ModelOutput::Delta(text)))
    }

    /// Report one request of a response that needs several.
    pub fn status(&self, status: ProviderStatus) -> Result<(), Failure> {
        self.send(Ok(ModelOutput::Status(status)))
    }

    fn send(&self, item: Item) -> Result<(), Failure> {
        self.sender
            .send(item)
            .map_err(|_| fail("provider stream consumer disconnected"))
    }
}

/// Run `receive` on its own thread. It returns the final status and the output
/// that ends the response: a tool call or its completion. Dropping the stream
/// cancels the transfer and waits for the thread.
pub fn stream(
    name: &str,
    activation: Option<Cancellation>,
    receive: impl FnOnce(&Response) -> Result<(ProviderStatus, ModelOutput), Failure> + Send + 'static,
) -> Result<ModelStream, Failure> {
    let (sender, receiver) = sync_channel(8);
    let cancelled = Arc::new(AtomicBool::new(false));
    let response = Response {
        sender,
        cancelled: cancelled.clone(),
        activation: activation.clone(),
    };
    let worker = thread::Builder::new()
        .name(name.into())
        .spawn(move || {
            // A failed send means that the consumer left. Nobody needs the rest.
            let _ = response.send(Ok(ModelOutput::Info)).and_then(|()| {
                let (status, end) = match receive(&response) {
                    Ok(end) => end,
                    Err(error) => return response.send(Err(error)),
                };
                response.send(Ok(ModelOutput::Status(status)))?;
                response.send(Ok(end))
            });
        })
        .map_err(|_| fail("provider stream worker could not start"))?;
    Ok(Box::new(Stream {
        receiver: Some(receiver),
        cancelled,
        activation,
        worker: Some(worker),
        terminal: false,
    }))
}

struct Stream {
    receiver: Option<Receiver<Item>>,
    cancelled: Arc<AtomicBool>,
    activation: Option<Cancellation>,
    worker: Option<JoinHandle<()>>,
    terminal: bool,
}

impl Iterator for Stream {
    type Item = Item;

    fn next(&mut self) -> Option<Item> {
        if self.terminal {
            return None;
        }
        let item = loop {
            if self
                .activation
                .as_ref()
                .is_some_and(Cancellation::is_cancelled)
            {
                self.cancelled.store(true, Ordering::Release);
                break Err(fail("model activation cancelled"));
            }
            match self
                .receiver
                .as_ref()
                .expect("live receiver")
                .recv_timeout(Duration::from_millis(20))
            {
                Ok(item) => break item,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    break Err(fail("provider stream worker ended without completion"));
                }
            }
        };
        self.terminal = matches!(
            &item,
            Ok(ModelOutput::Complete | ModelOutput::Tool(_)) | Err(_)
        );
        Some(item)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        // Disconnect before joining: a worker blocked on backpressure must wake.
        self.receiver.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
