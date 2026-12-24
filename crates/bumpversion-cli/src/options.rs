//! Command-line options and parsing for bumpversion CLI.
//!
//! Defines flags, positional arguments, and configuration overrides via environment.
use bumpversion::config;
use clap::{CommandFactory as _, FromArgMatches as _, parser::ValueSource};
use std::ffi::OsString;
use std::path::PathBuf;

/// Subcommands for the CLI.
#[derive(clap::Parser, Debug, Clone)]
pub enum SubCommand {
    #[clap(name = "major")]
    Major,
    #[clap(name = "minor")]
    Minor,
    #[clap(name = "patch")]
    Patch,
    /// Commit and tag an already-applied version bump without replacing versions.
    #[clap(name = "finalize")]
    Finalize,
    #[clap(name = "show")]
    Show(ShowOptions),
    #[clap(name = "show-bump")]
    ShowBump(ShowBumpOptions),
    #[clap(name = "bump")]
    Bump(BumpOptions),
}

#[derive(clap::Args, Debug, Clone)]
pub struct ShowOptions {
    #[arg(help = "The variables or configuration settings to show")]
    pub variables: Vec<String>,
}

#[derive(clap::Args, Debug, Clone)]
pub struct ShowBumpOptions {
    #[arg(help = "The version component to bump")]
    pub component: Option<String>,

    #[arg()]
    pub args: Vec<String>,
}

#[derive(clap::Args, Debug, Clone)]
pub struct BumpOptions {
    #[arg(help = "The version component to bump")]
    pub component: String,

    #[arg()]
    pub args: Vec<String>,
}

/// Logging flags to `#[command(flatten)]` into your CLI
#[derive(clap::Args, Debug, Clone, Copy, Default)]
pub struct Verbosity {
    #[arg(
        long,
        short = 'v',
        action = clap::ArgAction::Count,
        global = true,
        help = "Increase logging verbosity",
        long_help = None,
    )]
    pub verbose: u8,

    #[arg(
        long,
        short = 'q',
        action = clap::ArgAction::Count,
        global = true,
        help = "Decrease logging verbosity",
        long_help = None,
        conflicts_with = "verbose",
    )]
    pub quiet: u8,
}

/// CLI options for the `bumpversion` command.
#[derive(clap::Parser, Debug, Clone)]
#[clap(
    name = "bumpversion",
    version = option_env!("CARGO_PKG_VERSION").unwrap_or("unknown"),
    about = "bump git version",
    author = "romnn <contact@romnn.com>",
)]
pub struct Options {
    #[clap(
        long = "dir",
        help = "repository directory to run bumpversion in",
        env = "BUMPVERSION_DIR",
        global = true
    )]
    pub dir: Option<PathBuf>,

    #[clap(
        long = "config-file",
        help = "config file to read most of the variables from",
        env = "BUMPVERSION_CONFIG_FILE",
        global = true
    )]
    pub config_file: Option<PathBuf>,

    #[arg(
        long = "color",
        env = "BUMPVERSION_COLOR",
        help = "enable or disable color",
        global = true
    )]
    pub color_choice: Option<termcolor::ColorChoice>,

    #[command(flatten)]
    pub verbosity: Verbosity,

    #[arg(
        long = "log",
        env = "BUMPVERSION_LOG_LEVEL",
        aliases = ["log-level"],
        help = "Log level. When using a more sophisticated logging setup using RUST_LOG environment variable, this option is overwritten.",
        global = true,
    )]
    pub log_level: Option<tracing::metadata::Level>,

    #[clap(
        long = "allow-dirty",
        help = "don't abort if working directory is dirty",
        env = "BUMPVERSION_ALLOW_DIRTY",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub allow_dirty: Option<bool>,

    #[clap(
        long = "no-allow-dirty",
        help = "explicitly abort if dirty",
        env = "BUMPVERSION_NO_ALLOW_DIRTY",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub no_allow_dirty: Option<bool>,

    #[clap(
        long = "current-version",
        help = "version that needs to be updated",
        env = "BUMPVERSION_CURRENT_VERSION",
        global = true
    )]
    pub current_version: Option<String>,

    #[clap(
        long = "new-version",
        help = "new version that should be in the files",
        env = "BUMPVERSION_NEW_VERSION",
        global = true
    )]
    pub new_version: Option<String>,

    #[clap(
        long = "parse",
        help = "regex parsing the version string",
        env = "BUMPVERSION_PARSE",
        global = true
    )]
    pub parse_version_pattern: Option<String>,

    #[clap(
        long = "serialize",
        help = "how to format what is parsed back to a version",
        env = "BUMPVERSION_SERIALIZE",
        global = true
    )]
    pub serialize_version_patterns: Option<Vec<String>>,

    #[clap(
        long = "search",
        help = "template for complete string to search",
        env = "BUMPVERSION_SEARCH",
        global = true
    )]
    pub search: Option<String>,

    #[clap(
        long = "replace",
        help = "template for complete string to replace",
        env = "BUMPVERSION_REPLACE",
        global = true
    )]
    pub replace: Option<String>,

    #[clap(
        long = "regex",
        help = "treat the search parameter as a regular expression",
        env = "BUMPVERSION_REGEX",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub regex: Option<bool>,

    #[clap(
        long = "no-regex",
        help = "explicitly do not treat the search parameter as a regular expression",
        env = "BUMPVERSION_NO_REGEX",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub no_regex: Option<bool>,

    #[clap(
        long = "no-configured-files", 
        help = "only replace the version in files specified on the command line, ignoring the files from the configuration file",
        env = "BUMPVERSION_NO_CONFIGURED_FILES",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub no_configured_files: Option<bool>,

    #[clap(
        long = "ignore-missing-files", 
        help = "ignore any missing files when searching and replacing in files",
        env = "BUMPVERSION_IGNORE_MISSING_FILES",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub ignore_missing_files: Option<bool>,

    #[clap(
        long = "no-ignore-missing-files", 
        help = "do not allow missing files when searching and replacing in files",
        env = "BUMPVERSION_NO_IGNORE_MISSING_FILES",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub no_ignore_missing_files: Option<bool>,

    #[clap(
        long = "ignore-missing-version", 
        help = "ignore any missing versions when searching and replacing in files",
        env = "BUMPVERSION_IGNORE_MISSING_VERSION",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub ignore_missing_version: Option<bool>,

    #[clap(
        long = "no-ignore-missing-version", 
        help = "do not allow missing versions when searching and replacing in files",
        env = "BUMPVERSION_NO_IGNORE_MISSING_VERSION",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub no_ignore_missing_version: Option<bool>,

    #[clap(
        short = 'n',
        long = "dry-run",
        help = "don't write any files, just pretend.",
        env = "BUMPVERSION_DRY_RUN",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub dry_run: Option<bool>,

    #[clap(
        long = "commit",
        help = "commit to version control",
        env = "BUMPVERSION_COMMIT",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub commit: Option<bool>,

    #[clap(
        long = "no-commit",
        help = "do not commit to version control",
        env = "BUMPVERSION_NO_COMMIT",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub no_commit: Option<bool>,

    #[clap(
        short = 'a',
        long = "commit-all",
        help = "commit every modified tracked file with the bump (implies --allow-dirty)",
        env = "BUMPVERSION_COMMIT_ALL",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub commit_all: Option<bool>,

    #[clap(
        long = "no-commit-all",
        help = "commit only the files of the release",
        env = "BUMPVERSION_NO_COMMIT_ALL",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub no_commit_all: Option<bool>,

    #[clap(
        long = "tag",
        help = "create a tag in version control",
        env = "BUMPVERSION_TAG",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub tag: Option<bool>,

    #[clap(
        long = "no-tag",
        help = "do not create a tag in version control",
        env = "BUMPVERSION_NO_TAG",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub no_tag: Option<bool>,

    #[clap(
        long = "sign-tags",
        help = "sign tags if created",
        env = "BUMPVERSION_SIGN_TAGS",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub sign_tags: Option<bool>,

    #[clap(
        long = "no-sign-tags",
        help = "do not sign tags if created",
        env = "BUMPVERSION_NO_SIGN_TAGS",
        action = clap::ArgAction::SetTrue,
        global = true,
    )]
    pub no_sign_tags: Option<bool>,

    #[clap(
        long = "tag-name",
        help = "tag name (only works with --tag)",
        env = "BUMPVERSION_TAG_NAME",
        global = true
    )]
    pub tag_name: Option<String>,

    #[clap(
        long = "tag-message",
        help = "tag message",
        env = "BUMPVERSION_TAG_MESSAGE",
        global = true
    )]
    pub tag_message: Option<String>,

    #[clap(
        short = 'm',
        long = "message",
        help = "commit message",
        env = "BUMPVERSION_MESSAGE",
        global = true
    )]
    pub commit_message: Option<String>,

    #[clap(
        long = "commit-args",
        help = "extra arguments to commit command",
        env = "BUMPVERSION_COMMIT_ARGS",
        global = true
    )]
    pub commit_args: Option<String>,

    #[clap(subcommand)]
    pub command: Option<SubCommand>,

    #[arg()]
    pub args: Vec<String>,
}

/// Print the help, the version or the usage error that `clap` stopped at, and exit.
fn exit(message: &clap::Error) -> ! {
    let code = match message.print() {
        // Help and version go to stdout. An error message that cannot be printed keeps its code.
        Err(err) if !message.use_stderr() => {
            crate::common::print_error(format_args!(
                "{}",
                crate::error::render(&crate::error::Error::Output(err))
            ));
            1
        }
        _ => message.exit_code(),
    };
    std::process::exit(code)
}

/// Parse `args`, or print the usage error and exit.
///
/// Every `--x` and `--no-x` pair is resolved into the field of `--x`.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Options {
    let matches = Options::command()
        .try_get_matches_from(args)
        .unwrap_or_else(|err| exit(&err));
    let mut options = Options::from_arg_matches(&matches).unwrap_or_else(|err| exit(&err));

    // clap reports a flag that is not given as `Some(false)`, so ask where each value comes from.
    let is_from = |id: &str, source| matches.value_source(id) == Some(source);

    // The command line wins over the environment, whichever flag of the pair each of them uses.
    for (id, flag) in [
        ("allow_dirty", &mut options.allow_dirty),
        ("regex", &mut options.regex),
        ("ignore_missing_files", &mut options.ignore_missing_files),
        (
            "ignore_missing_version",
            &mut options.ignore_missing_version,
        ),
        ("commit", &mut options.commit),
        ("commit_all", &mut options.commit_all),
        ("tag", &mut options.tag),
        ("sign_tags", &mut options.sign_tags),
    ] {
        let no_id = format!("no_{id}");
        *flag = if is_from(id, ValueSource::CommandLine) {
            Some(true)
        } else if is_from(&no_id, ValueSource::CommandLine) {
            Some(false)
        } else if is_from(id, ValueSource::EnvVariable) {
            Some(matches.get_flag(id))
        } else {
            // `BUMPVERSION_NO_X=false` asks for nothing.
            matches.get_flag(&no_id).then_some(false)
        };
    }

    // `--commit-all` implies `--allow-dirty`, and like any flag it overrides the environment.
    let commit_all = options.commit_all.filter(|commit_all| *commit_all);
    let is_dirty_flag_given = is_from("allow_dirty", ValueSource::CommandLine)
        || is_from("no_allow_dirty", ValueSource::CommandLine);
    options.allow_dirty = if is_from("commit_all", ValueSource::CommandLine) && !is_dirty_flag_given
    {
        commit_all
    } else {
        options.allow_dirty.or(commit_all)
    };

    // These have no counterpart, so they can only be enabled.
    options.no_configured_files = options.no_configured_files.filter(|flag| *flag);
    options.dry_run = options.dry_run.filter(|flag| *flag);

    options
}

/// Errors in the command-line arguments that clap cannot check itself.
#[derive(thiserror::Error, Debug)]
pub enum Error {
    /// A positional argument looks like a flag this CLI does not know.
    #[error("unknown flag {0:?}")]
    UnknownFlag(String),
    /// The first positional argument is not a configured version component.
    #[error("{component:?} is not a version component; expected one of {components:?}")]
    UnknownComponent {
        /// The argument that was given.
        component: String,
        /// The components the configuration defines.
        components: Vec<String>,
    },
    /// A template option is not a valid format string.
    #[error("invalid value for --{option}")]
    FormatString {
        /// The option that was given, without its leading dashes.
        option: &'static str,
        /// Underlying parse error.
        #[source]
        source: bumpversion::f_string::ParseError,
    },
    /// `--parse` is not a valid regular expression.
    #[error("invalid value for --parse")]
    ParsePattern(#[source] regex::Error),
}

/// Split the positional arguments into the component to bump and the files to include.
///
/// # Errors
///
/// Returns [`Error::UnknownFlag`] for a positional argument that looks like a flag, and
/// [`Error::UnknownComponent`] if the first argument is not a configured version component.
pub fn parse_positional_arguments(
    options: &mut Options,
    components: &config::VersionComponentConfigs,
) -> Result<(Option<String>, Vec<PathBuf>), Error> {
    let mut cli_files = vec![];
    let mut bump: Option<String> = None;

    if let Some(command) = &options.command {
        match command {
            SubCommand::Major => bump = Some("major".to_string()),
            SubCommand::Minor => bump = Some("minor".to_string()),
            SubCommand::Patch => bump = Some("patch".to_string()),
            SubCommand::Bump(opts) => {
                bump = Some(opts.component.clone());
                cli_files.extend(opts.args.iter().map(PathBuf::from));
            }
            SubCommand::Finalize | SubCommand::Show(_) | SubCommand::ShowBump(_) => {
                // These commands don't produce a 'bump' action or files in the same way
                // They are handled separately in common.rs
            }
        }
    } else if !options.args.is_empty() {
        // No subcommand, check legacy args
        // first, check for invalid flags in the args
        for arg in &options.args {
            if arg.starts_with("--") {
                return Err(Error::UnknownFlag(arg.clone()));
            }
        }

        // first argument must be version component to bump
        let component = options.args.remove(0);
        if components.contains_key(&component) {
            bump = Some(component);

            // remaining arguments are files
            cli_files.extend(options.args.drain(..).map(PathBuf::from));
        } else {
            return Err(Error::UnknownComponent {
                component,
                components: components.keys().cloned().collect(),
            });
        }
    }

    Ok((bump, cli_files))
}

/// Build the global configuration overrides from the command-line options.
///
/// # Errors
///
/// Returns [`Error::FormatString`] for a template option that does not parse and
/// [`Error::ParsePattern`] for an invalid `--parse` pattern.
pub fn global_cli_config(options: &Options) -> Result<bumpversion::config::GlobalConfig, Error> {
    let format_string = |option: &'static str, value: &str| {
        bumpversion::f_string::PythonFormatString::parse(value)
            .map_err(|source| Error::FormatString { option, source })
    };

    let search_as_regex = options.regex.unwrap_or(false);

    let search = options
        .search
        .as_deref()
        .map(|search| {
            let format_string = format_string("search", search)?;
            let search = if search_as_regex {
                bumpversion::config::RegexTemplate::Regex(format_string)
            } else {
                bumpversion::config::RegexTemplate::Escaped(format_string)
            };
            Ok::<_, Error>(search)
        })
        .transpose()?;

    let parse_version_pattern = options
        .parse_version_pattern
        .as_deref()
        .map(str::parse::<bumpversion::config::Regex>)
        .transpose()
        .map_err(Error::ParsePattern)?;

    let serialize_version_patterns = options
        .serialize_version_patterns
        .as_ref()
        .map(|patterns| {
            patterns
                .iter()
                .map(|pattern| format_string("serialize", pattern))
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?;

    let tag_name = options
        .tag_name
        .as_deref()
        .map(|value| format_string("tag-name", value))
        .transpose()?;

    let tag_message = options
        .tag_message
        .as_deref()
        .map(|value| format_string("tag-message", value))
        .transpose()?;

    let commit_message = options
        .commit_message
        .as_deref()
        .map(|value| format_string("message", value))
        .transpose()?;

    let cli_overrides = bumpversion::config::GlobalConfig {
        allow_dirty: options.allow_dirty,
        current_version: options.current_version.clone(),
        parse_version_pattern,
        serialize_version_patterns,
        search,
        replace: options.replace.clone(),
        no_configured_files: options.no_configured_files,
        ignore_missing_files: options.ignore_missing_files,
        ignore_missing_version: options.ignore_missing_version,
        dry_run: options.dry_run,
        commit: options.commit,
        commit_all: options.commit_all,
        tag: options.tag,
        sign_tags: options.sign_tags,
        tag_name,
        tag_message,
        commit_message,
        commit_args: options.commit_args.clone(),
        ..bumpversion::config::GlobalConfig::empty()
    };
    Ok(cli_overrides)
}
