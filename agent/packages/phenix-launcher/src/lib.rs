//! Loads the plugins compiled into a program and runs the subcommand one of
//! them contributes. It knows no agent, provider or protocol.
pub use clap;
use clap::{ArgMatches, Args, Subcommand};
use phenix_plugin::{Contribution, Failure, PluginCatalog, PluginInstance, PluginSet, Registrar};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Display,
    process::ExitCode,
    sync::Arc,
};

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

/// Adds options to the subcommand of another plugin. That command decides what
/// to do with them; it can read them from its matches.
#[derive(Clone, Copy)]
pub struct Options {
    command: &'static str,
    id: &'static str,
    augment: fn(clap::Command) -> clap::Command,
}

impl Options {
    /// Add the options of a `#[derive(clap::Args)]` type under a unique ID.
    pub fn new<A: Args>(command: &'static str, id: &'static str) -> Self {
        Self {
            command,
            id,
            augment: A::augment_args,
        }
    }
}

impl Contribution for Options {
    const KIND: &'static str = "cli.options";
    fn id(&self) -> &str {
        self.id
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
    add_options(plugins, &mut commands)?;
    Ok(commands)
}

/// Every name that an option or group of this command occupies.
fn option_names(command: &clap::Command) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for option in command.get_arguments() {
        names.insert(option.get_id().to_string());
        let long = option.get_long().into_iter();
        let long = long.chain(option.get_all_aliases().into_iter().flatten());
        names.extend(long.map(|name| format!("--{name}")));
        let short = option.get_short().into_iter();
        let short = short.chain(option.get_all_short_aliases().into_iter().flatten());
        names.extend(short.map(|name| format!("-{name}")));
    }
    names.extend(command.get_groups().map(|group| group.get_id().to_string()));
    names
}

fn add_options(
    plugins: &PluginSet,
    commands: &mut BTreeMap<String, Command>,
) -> Result<(), String> {
    for snapshot in plugins.snapshots() {
        for (_, kind, id) in snapshot.keys() {
            if kind != Options::KIND {
                continue;
            }
            let options = snapshot
                .get::<Options>(id)
                .ok_or_else(|| named(snapshot.name(), &"unexpected contribution type"))?;
            let command = commands.get_mut(options.command).ok_or_else(|| {
                let error = format!("no plugin provides the command {:?}", options.command);
                named(snapshot.name(), &error)
            })?;
            let mut taken = option_names(&command.clap);
            taken.extend(["help", "--help", "-h"].map(str::to_owned));
            let added = option_names(&(options.augment)(clap::Command::new("options")));
            if let Some(name) = added.intersection(&taken).next() {
                let error = format!("{:?} already has the option {name:?}", options.command);
                return Err(named(snapshot.name(), &error));
            }
            command.clap = (options.augment)(command.clap.clone());
        }
    }
    Ok(())
}

/// The Clap definition of one command with the options of all plugins. Tests of
/// a plugin can parse arguments with it.
pub fn command(plugins: &PluginSet, name: &str) -> Result<clap::Command, String> {
    let mut commands = commands(plugins)?;
    let command = commands.remove(name);
    command
        .map(|command| command.clap)
        .ok_or_else(|| format!("no plugin provides the command {name:?}"))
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
    fn a_plugin_adds_options_to_the_command_of_another() {
        use clap::Arg;
        // Written by hand because this crate does not use Clap's derive.
        struct Speed;
        impl clap::FromArgMatches for Speed {
            fn from_arg_matches(_: &ArgMatches) -> Result<Self, clap::Error> {
                Ok(Self)
            }
            fn update_from_arg_matches(&mut self, _: &ArgMatches) -> Result<(), clap::Error> {
                Ok(())
            }
        }
        impl Args for Speed {
            fn augment_args(command: clap::Command) -> clap::Command {
                command.arg(Arg::new("speed").long("speed"))
            }
            fn augment_args_for_update(command: clap::Command) -> clap::Command {
                Self::augment_args(command)
            }
        }
        struct Adds(Options);
        impl PluginInstance for Adds {
            fn contribute(&self, registrar: &mut Registrar) -> Result<(), Failure> {
                registrar.add(self.0)
            }
        }
        let speed: Constructor = || Ok(Box::new(Adds(Options::new::<Speed>("go", "speed"))));
        let go: Constructor = || command(clap::Command::new("go"));
        // The plugin with the options may come first.
        for manifest in [[("a", speed), ("b", go)], [("b", go), ("a", speed)]] {
            let commands = commands(&load(&manifest).unwrap()).unwrap();
            let matches = program("test", &commands)
                .try_get_matches_from(["test", "go", "--speed", "3"])
                .unwrap();
            let (_, matches) = matches.subcommand().unwrap();
            assert_eq!(matches.get_one::<String>("speed").unwrap(), "3");
        }
        let missing = list(&[("a", speed)]).unwrap_err();
        assert!(
            missing.contains(r#"plugin "a": no plugin provides the command "go""#),
            "{missing}"
        );
        let taken: Constructor = || {
            let speed = Arg::new("other").long("speed");
            command(clap::Command::new("go").arg(speed))
        };
        let error = list(&[("a", speed), ("b", taken)]).unwrap_err();
        assert!(
            error.contains(r#"plugin "a": "go" already has the option "--speed""#),
            "{error}"
        );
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
