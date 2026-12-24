use rmcp::{ServerHandler, ServiceExt};
use shell_mcp::server::Desktop;
use shell_mcp::session::Programs;
use shell_mcp::shared::server::Shared;
use std::path::PathBuf;
use std::time::Duration;
use tokio::signal::unix::{signal, SignalKind};
use tokio::time::timeout;

const USAGE: &str = "usage: shell-mcp --shell PATH --accessibility DIRECTORY [--no-sandbox]
                 [--visual | --input]

Serves MCP on stdin and stdout. Needs bwrap, dbus-run-session, grim, sh and the
sway from modules/shell-mcp.nix in PATH.
  --shell           the phenix-shell to start; the last one given counts
  --accessibility   D-Bus service files of at-spi2-core
  --no-sandbox      for places that are isolated already, such as a Nix build

Without these, the shell runs hidden and apart from your desktop. With them, the
agent gets only what you pick in the share dialog of your own Hyprland desktop.
  --visual          it can see that
  --input           it can also click and type in it";

enum Mode {
    Hidden(Programs),
    Shared { input: bool },
}

fn arguments() -> Option<Mode> {
    let (mut shell, mut accessibility, mut sandbox) = (None, None, true);
    let (mut visual, mut input) = (false, false);
    let mut args = std::env::args_os().skip(1);
    while let Some(name) = args.next() {
        match name.to_str()? {
            "--shell" => shell = Some(PathBuf::from(args.next()?)),
            "--accessibility" => accessibility = Some(PathBuf::from(args.next()?)),
            "--no-sandbox" => sandbox = false,
            "--visual" => visual = true,
            "--input" => input = true,
            _ => return None,
        }
    }
    if visual || input {
        return Some(Mode::Shared { input });
    }
    Some(Mode::Hidden(Programs {
        shell: shell?,
        accessibility: accessibility?,
        sandbox,
    }))
}

/// Until the client asks this program to end, other than by closing its input.
async fn told_to_end() -> std::io::Result<()> {
    let (mut terminate, mut interrupt) = (signal(SignalKind::terminate())?, signal(SignalKind::interrupt())?);
    tokio::select! {
        _ = terminate.recv() => {}
        _ = interrupt.recv() => {}
    }
    Ok(())
}

async fn serve(server: impl ServerHandler) -> Result<(), Box<dyn std::error::Error>> {
    let service = server.serve(rmcp::transport::stdio()).await?;
    tokio::select! {
        ended = service.waiting() => drop(ended?),
        told = told_to_end() => told?,
    }
    Ok(())
}

/// How long a session has to end. A call that still runs has it.
const ENDING: Duration = Duration::from_secs(5);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Runtime::new()?;
    let result = runtime.block_on(start());
    // Ends calls that still run. Does not wait for more input, as a drop would.
    runtime.shutdown_timeout(Duration::from_secs(1));
    result
}

async fn start() -> Result<(), Box<dyn std::error::Error>> {
    match arguments() {
        Some(Mode::Hidden(programs)) => {
            let desktop = Desktop::new(programs);
            serve(desktop.clone()).await?;
            let _ = timeout(ENDING, desktop.end()).await;
        }
        Some(Mode::Shared { input }) => {
            let shared = Shared::new(input);
            serve(shared.clone()).await?;
            let _ = timeout(ENDING, shared.end()).await;
        }
        None => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
    Ok(())
}
