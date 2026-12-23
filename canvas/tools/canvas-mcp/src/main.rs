use canvas_mcp::{app::Launch, server::Canvas};
use rmcp::ServiceExt;
use std::path::PathBuf;

const USAGE: &str = "usage: canvas-mcp --app PATH [--scenarios DIRECTORY]

Serves MCP on stdin and stdout.
  --app         a verification build of phenix-canvas
  --scenarios   where scenarios are read and saved (default: scenarios)";

fn arguments() -> Option<(PathBuf, PathBuf)> {
    let (mut app, mut scenarios) = (
        std::env::var_os("PHENIX_CANVAS_APP").map(PathBuf::from),
        PathBuf::from("scenarios"),
    );
    let mut args = std::env::args_os().skip(1);
    while let Some(name) = args.next() {
        let value = PathBuf::from(args.next()?);
        match name.to_str()? {
            "--app" => app = Some(value),
            "--scenarios" => scenarios = value,
            _ => return None,
        }
    }
    Some((app?, scenarios))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some((app, scenarios)) = arguments() else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };
    let launch = Launch {
        app,
        visible: false,
        window: None,
    };
    let service = Canvas::new(launch, scenarios).serve(rmcp::transport::stdio()).await?;
    service.waiting().await?;
    Ok(())
}
