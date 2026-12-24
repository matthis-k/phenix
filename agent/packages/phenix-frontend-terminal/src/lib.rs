//! Reads one prompt per line and writes the answer as it arrives. A newline
//! follows an answer only once the turn is stored.
use phenix_kernel::CallbackError;
use phenix_sessions::{Event, Frontend, Listener, Message, Outcome, Service};
use std::{
    convert::Infallible,
    io::{self, BufRead, Write},
    sync::{Arc, Mutex, PoisonError, mpsc},
};

/// Plugin entry point.
pub fn frontend() -> Result<Frontend, Infallible> {
    Ok(Frontend::new("terminal", |service, session| {
        serve(service, session, io::stdin().lock(), io::stdout())
    }))
}

struct Output<W> {
    session: String,
    /// The first failed write ends the output.
    writer: Mutex<io::Result<W>>,
}

impl<W: Write> Output<W> {
    fn write(&self, text: &str) {
        let mut writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        if let Ok(output) = &mut *writer
            && let Err(error) = output
                .write_all(text.as_bytes())
                .and_then(|()| output.flush())
        {
            *writer = Err(error);
        }
    }

    fn check(&self) -> io::Result<()> {
        match &*self.writer.lock().unwrap_or_else(PoisonError::into_inner) {
            Ok(_) => Ok(()),
            Err(error) => Err(io::Error::new(error.kind(), error.to_string())),
        }
    }
}

impl<W: Write + Send> Listener for Output<W> {
    fn event(&self, session: &str, event: &Event) {
        if let Event::Text(text) = event
            && session == self.session
        {
            self.write(text);
        }
    }
}

fn serve(
    service: &Service,
    session: &str,
    input: impl BufRead,
    output: impl Write + Send + 'static,
) -> Result<(), CallbackError> {
    let output = Arc::new(Output {
        session: session.into(),
        writer: Mutex::new(Ok(output)),
    });
    service.listen(output.clone());
    for line in input.lines() {
        let prompt = line?;
        if prompt.is_empty() {
            continue;
        }
        let (ended, result) = mpsc::channel();
        service.send(session, Message::user(prompt), move |result| {
            let _ = ended.send(result);
        })?;
        match result.recv()?.outcome {
            Outcome::Complete => output.write("\n"),
            Outcome::Cancelled => return Err("the turn was stopped".into()),
            Outcome::Failed(problem) => return Err(problem.into()),
        }
        output.check()?;
    }
    Ok(())
}
