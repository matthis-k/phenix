use rmcp::ServiceExt;
use shell_mcp::server::Desktop;
use shell_mcp::session::Programs;
use std::path::PathBuf;

const USAGE: &str = "usage: shell-mcp --shell PATH --accessibility DIRECTORY [--no-sandbox]

Serves MCP on stdin and stdout. Needs bwrap, dbus-run-session, grim, sh and the
sway from modules/shell-mcp.nix in PATH.
  --shell           the phenix-shell to start; the last one given counts
  --accessibility   D-Bus service files of at-spi2-core
  --no-sandbox      for places that are isolated already, such as a Nix build";

fn arguments() -> Option<Programs> {
    let (mut shell, mut accessibility, mut sandbox) = (None, None, true);
    let mut args = std::env::args_os().skip(1);
    while let Some(name) = args.next() {
        match name.to_str()? {
            "--shell" => shell = Some(PathBuf::from(args.next()?)),
            "--accessibility" => accessibility = Some(PathBuf::from(args.next()?)),
            "--no-sandbox" => sandbox = false,
            _ => return None,
        }
    }
    Some(Programs {
        shell: shell?,
        accessibility: accessibility?,
        sandbox,
    })
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(programs) = arguments() else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };
    let desktop = Desktop::new(programs);
    let service = desktop.clone().serve(rmcp::transport::stdio()).await?;
    service.waiting().await?;
    desktop.end().await;
    Ok(())
}
