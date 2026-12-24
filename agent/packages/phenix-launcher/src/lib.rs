//! Loads the plugins compiled into a program and runs the subcommand one of
//! them contributes. It knows no agent, provider or protocol.
pub use clap;
use clap::{ArgMatches, Args, Subcommand};
use phenix_plugin::{Contribution, Failure, PluginCatalog, PluginInstance, PluginSet, Registrar};
use std::{collections::BTreeMap, fmt::Display, process::ExitCode, sync::Arc};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
/// The loaded plugins. They live until the process exits.
pub type Plugins = &'static PluginSet;

/// A plugin's constructor, as listed by the program that links it.
pub type Constructor = fn() -> Result<Box<dyn PluginInstance>, Error>;
/// Plugin names and constructors. The order has no meaning.
pub type Manifest<'a> = &'a [(&'a str, Constructor)];

type Run = dyn Fn(&ArgMatches, Plugins) -> Result<ExitCode, Error> + Send + Sync;
type Check = fn(&PluginSet) -> Result<(), String>;

/// A subcommand contributed by a plugin. It is an ordinary Clap command, so
/// help, usage and argument errors look the same for every plugin.
#[derive(Clone)]
pub struct Command {
    clap: clap::Command,
    run: Arc<Run>,
    check: Option<Check>,
}

impl Command {
    /// Use a hand-built Clap command and its raw matches.
    pub fn new(
        clap: clap::Command,
        run: impl Fn(&ArgMatches, Plugins) -> Result<ExitCode, Error> + Send + Sync + 'static,
    ) -> Self {
        Self {
            clap,
            run: Arc::new(run),
            check: None,
        }
    }

    /// Add the options of a `#[derive(clap::Args)]` type.
    pub fn with_args<A: Args>(
        clap: clap::Command,
        run: impl Fn(A, Plugins) -> Result<ExitCode, Error> + Send + Sync + 'static,
    ) -> Self {
        Self::new(A::augment_args(clap), move |matches, plugins| {
            run(A::from_arg_matches(matches)?, plugins)
        })
    }

    /// Add the subcommands of a `#[derive(clap::Subcommand)]` type.
    pub fn with_subcommands<S: Subcommand>(
        clap: clap::Command,
        run: impl Fn(S, Plugins) -> Result<ExitCode, Error> + Send + Sync + 'static,
    ) -> Self {
        let clap = clap.subcommand_required(true).arg_required_else_help(true);
        Self::new(S::augment_subcommands(clap), move |matches, plugins| {
            run(S::from_arg_matches(matches)?, plugins)
        })
    }

    /// Check the loaded plugins this command works with, before any command
    /// runs. A failure stops the program, and its build.
    pub fn check(mut self, check: Check) -> Self {
        self.check = Some(check);
        self
    }
}

impl Contribution for Command {
    const KIND: &'static str = "cli.command";
    fn id(&self) -> &str {
        self.clap.get_name()
    }
}

/// A command alone is a plugin.
impl PluginInstance for Command {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        registrar.add(self.clone())
    }
}

struct Erased(Box<dyn PluginInstance>);

impl PluginInstance for Erased {
    fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
        self.0.contribute(registrar)
    }
}

fn named(plugin: &str, error: &dyn Display) -> String {
    format!("plugin {plugin:?}: {error}")
}

/// Load every listed plugin. An error names the plugin that caused it.
pub fn load(manifest: Manifest) -> Result<PluginSet, String> {
    let mut catalog = PluginCatalog::new();
    let mut registered = Vec::new();
    for (name, constructor) in manifest {
        let plugin = Erased(constructor().map_err(|error| named(name, &error))?);
        let key = catalog
            .register(*name, Ok)
            .map_err(|error| named(name, &error))?;
        registered.push((name, key, plugin));
    }
    let mut plugins = catalog.instance();
    for (name, key, plugin) in registered {
        plugins
            .load(&key, plugin)
            .map_err(|error| named(name, &error))?;
    }
    Ok(plugins)
}

/// The commands of all plugins by name. Clap itself only reports two commands
/// with one name in debug builds, so this does.
fn commands(plugins: &PluginSet) -> Result<BTreeMap<String, Command>, String> {
    let mut owners = BTreeMap::from([("help".to_owned(), "the launcher".to_owned())]);
    let mut commands = BTreeMap::new();
    for snapshot in plugins.snapshots() {
        for (_, kind, id) in snapshot.keys() {
            if kind != Command::KIND {
                continue;
            }
            let command = snapshot
                .get::<Command>(id)
                .ok_or_else(|| named(snapshot.name(), &"unexpected contribution type"))?;
            for name in std::iter::once(id).chain(command.clap.get_all_aliases()) {
                let owner = format!("plugin {:?}", snapshot.name());
                if let Some(other) = owners.insert(name.to_owned(), owner) {
                    let error = format!("command {name:?} is already provided by {other}");
                    return Err(named(snapshot.name(), &error));
                }
            }
            if let Some(check) = command.check {
                check(plugins)?;
            }
            commands.insert(id.to_owned(), (*command).clone());
        }
    }
    Ok(commands)
}

fn program(name: &'static str, commands: &BTreeMap<String, Command>) -> clap::Command {
    let program = clap::Command::new(name)
        .version(env!("CARGO_PKG_VERSION"))
        .arg_required_else_help(true)
        .subcommands(commands.values().map(|command| command.clap.clone()));
    if commands.is_empty() {
        program.after_help("No plugin provides a command.")
    } else {
        program.subcommand_required(true)
    }
}

/// Load the plugins, parse the arguments and run the chosen command.
pub fn main(name: &'static str, manifest: Manifest) -> ExitCode {
    match run(name, manifest) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(name: &'static str, manifest: Manifest) -> Result<ExitCode, Error> {
    let plugins: Plugins = Box::leak(Box::new(load(manifest)?));
    let commands = commands(plugins)?;
    let matches = program(name, &commands).get_matches();
    match matches.subcommand() {
        Some((name, matches)) => (commands[name].run)(matches, plugins),
        None => Ok(ExitCode::SUCCESS),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(clap: clap::Command) -> Result<Box<dyn PluginInstance>, Error> {
        Ok(Box::new(Command::new(clap, |_, _| Ok(ExitCode::SUCCESS))))
    }

    fn list(manifest: Manifest) -> Result<Vec<String>, String> {
        let commands = commands(&load(manifest)?)?;
        program("test", &commands).debug_assert();
        Ok(commands.into_keys().collect())
    }

    #[test]
    fn commands_come_only_from_plugins() {
        assert!(list(&[]).unwrap().is_empty());
        let help = program("test", &BTreeMap::new()).render_help().to_string();
        assert!(help.contains("No plugin provides a command."), "{help}");
        let both = list(&[
            ("second", || command(clap::Command::new("two"))),
            ("first", || command(clap::Command::new("one"))),
        ]);
        assert_eq!(both.unwrap(), ["one", "two"]);
    }

    #[test]
    fn errors_name_the_plugins() {
        let same =
            |clap: Constructor| list(&[("a", || command(clap::Command::new("go"))), ("b", clap)]);
        for clap in [
            (|| command(clap::Command::new("go"))) as Constructor,
            || command(clap::Command::new("other").alias("go")),
        ] {
            let error = same(clap).unwrap_err();
            assert!(
                error.contains(r#"command "go" is already provided by plugin "a""#),
                "{error}"
            );
            assert!(error.contains(r#"plugin "b""#), "{error}");
        }
        let reserved = list(&[("a", || command(clap::Command::new("help")))]).unwrap_err();
        assert!(reserved.contains("the launcher"), "{reserved}");
        let broken = list(&[("a", || Err("bad URL".into()))]).unwrap_err();
        assert_eq!(broken, r#"plugin "a": bad URL"#);
    }

    #[test]
    fn a_failed_check_stops_loading() {
        let error = list(&[("a", || {
            let command = Command::new(clap::Command::new("go"), |_, _| Ok(ExitCode::SUCCESS));
            Ok(Box::new(command.check(|_| Err("nothing to list".into()))))
        })]);
        assert_eq!(error.unwrap_err(), "nothing to list");
    }
}
