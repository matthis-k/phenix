//! Outside plugins for the launcher's Nix override.
use humantime as _;
use phenix_graph::Failure;
use phenix_launcher::{Command, clap};
use phenix_provider::{ApiKey, Endpoint, ProviderDefinition};
use phenix_provider_openai::ChatCompletions;
use std::{convert::Infallible, process::ExitCode};

pub fn definition() -> Result<ProviderDefinition, Failure> {
    ProviderDefinition::single(
        "example-rust",
        Endpoint::new("https://rust.example.com/v1")?,
        ApiKey::bearer(),
        ChatCompletions::default(),
    )
}

pub fn command() -> Result<Command, Infallible> {
    let clap = clap::Command::new("example")
        .about("Greet someone")
        .arg(clap::Arg::new("name").long("name").required(true));
    Ok(Command::new(clap, |matches, _| {
        println!("Hello {}", matches.get_one::<String>("name").expect("required"));
        Ok(ExitCode::SUCCESS)
    }))
}
