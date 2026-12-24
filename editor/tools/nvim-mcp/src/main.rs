use nvim_mcp::server::Nvim;
use rmcp::ServiceExt;
use std::path::PathBuf;

const USAGE: &str = "usage: nvim-mcp --editor PATH [--font FILE]...

Serves MCP on stdin and stdout.
  --editor   the Neovim to start; the last one given counts
  --font     TrueType fonts for pictures: a monospace one first, then fallbacks";

fn arguments() -> Option<(PathBuf, Vec<PathBuf>)> {
    let (mut editor, mut fonts) = (None, vec![]);
    let mut args = std::env::args_os().skip(1);
    while let Some(name) = args.next() {
        let value = PathBuf::from(args.next()?);
        match name.to_str()? {
            "--editor" => editor = Some(value),
            "--font" => fonts.push(value),
            _ => return None,
        }
    }
    Some((editor?, fonts))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some((editor, fonts)) = arguments() else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };
    let nvim = Nvim::new(editor, fonts);
    let service = nvim.clone().serve(rmcp::transport::stdio()).await?;
    service.waiting().await?;
    nvim.end().await;
    Ok(())
}
