use rmcp::ServiceExt;
use shell_mcp::server::Desktop;
use shell_mcp::session::Programs;
use shell_mcp::shared::server::Shared;
use std::path::PathBuf;

const USAGE: &str = "usage: shell-mcp --shell PATH --accessibility DIRECTORY [--no-sandbox]
                 [--visual | --input]

Serves MCP on stdin and stdout. Needs bwrap, dbus-run-session, grim, sh and the
sway from modules/shell-mcp.nix in PATH.
  --shell           the phenix-shell to start; the last one given counts
  --accessibility   D-Bus service files of at-spi2-core
  --no-sandbox      for places that are isolated already, such as a Nix build

Without these, the shell runs hidden and apart from your desktop. With them, the
agent gets only what you pick in the share dialog of your own Hyprland desktop.
Needs gst-launch-1.0 in PATH.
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

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    match arguments() {
        Some(Mode::Hidden(programs)) => {
            let desktop = Desktop::new(programs);
            let service = desktop.clone().serve(rmcp::transport::stdio()).await?;
            service.waiting().await?;
            desktop.end().await;
        }
        Some(Mode::Shared { input }) => {
            let shared = Shared::new(input);
            let service = shared.clone().serve(rmcp::transport::stdio()).await?;
            service.waiting().await?;
            shared.end().await;
        }
        None => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
    Ok(())
}
