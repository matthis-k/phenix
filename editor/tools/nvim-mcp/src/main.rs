use nvim_mcp::{scenario, server::Nvim};
use rmcp::ServiceExt;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;
use tokio::signal::unix::{signal, SignalKind};
use tokio::time::timeout;

const USAGE: &str = "usage: nvim-mcp --editor PATH [--font FILE]... [play [--artifacts DIRECTORY] FILE...]

Serves MCP on stdin and stdout, or plays scenario files and exits.
  --editor      the Neovim to start; the last one given counts
  --font        TrueType fonts for pictures: a monospace one first, then fallbacks
  --artifacts   where to write what `look` steps and failures show
  FILE          a scenario, or a directory of them";

struct Arguments {
    editor: PathBuf,
    fonts: Vec<PathBuf>,
    play: Option<Vec<PathBuf>>,
    artifacts: Option<PathBuf>,
}

fn arguments() -> Option<Arguments> {
    let (mut editor, mut fonts, mut play, mut artifacts) = (None, vec![], None, None);
    let mut args = std::env::args_os().skip(1);
    while let Some(argument) = args.next() {
        match (argument.to_str(), &mut play) {
            (Some("--editor"), None) => editor = Some(args.next()?.into()),
            (Some("--font"), None) => fonts.push(args.next()?.into()),
            (Some("play"), None) => play = Some(vec![]),
            (Some("--artifacts"), Some(_)) => artifacts = Some(args.next()?.into()),
            (Some(option), _) if option.starts_with('-') => return None,
            (_, Some(files)) => files.push(argument.into()),
            _ => return None,
        }
    }
    if play.as_ref().is_some_and(Vec::is_empty) {
        return None;
    }
    Some(Arguments {
        editor: editor?,
        fonts,
        play,
        artifacts,
    })
}

/// Play every file, whether or not one before it failed.
async fn play(arguments: &Arguments, paths: &[PathBuf]) -> Result<bool, String> {
    let mut passed = true;
    for path in paths {
        for file in scenario::files(path)? {
            let pictures = arguments.artifacts.is_some();
            match scenario::play(&arguments.editor, &file, &arguments.fonts, pictures).await {
                Err(e) => {
                    passed = false;
                    println!("FAIL {e}");
                }
                Ok(report) => {
                    println!("{}", report.summary());
                    if let Some(failure) = &report.failure {
                        passed = false;
                        if let Some(screen) = &failure.screen {
                            println!("{}", screen.text);
                        }
                    }
                    if let Some(directory) = &arguments.artifacts {
                        scenario::save_pictures(&report, directory)
                            .map_err(|e| format!("{}: {e}", directory.display()))?;
                    }
                }
            }
        }
    }
    Ok(passed)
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

fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Runtime::new()?;
    let result = runtime.block_on(start());
    // Ends calls that still run. Does not wait for more input, as a drop would.
    runtime.shutdown_timeout(Duration::from_secs(1));
    result
}

async fn start() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let Some(arguments) = arguments() else {
        eprintln!("{USAGE}");
        return Ok(ExitCode::from(2));
    };
    if let Some(paths) = &arguments.play {
        return Ok(if play(&arguments, paths).await? {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }
    let nvim = Nvim::new(arguments.editor, arguments.fonts);
    let service = nvim.clone().serve(rmcp::transport::stdio()).await?;
    tokio::select! {
        ended = service.waiting() => drop(ended?),
        told = told_to_end() => told?,
    }
    // A call that still runs has the session.
    let _ = timeout(Duration::from_secs(5), nvim.end()).await;
    Ok(ExitCode::SUCCESS)
}
