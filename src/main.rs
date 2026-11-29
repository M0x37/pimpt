use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "pimpt",
    version,
    about = "Interactive Windows Terminal setup assistant",
    disable_version_flag = true
)]
struct Cli {
    /// Apply settings non-interactively from a JSON config file
    #[arg(long, value_name = "PATH")]
    apply: Option<String>,

    /// Preview changes without writing. Can be used alone with a config path, or together with --apply.
    #[arg(long, value_name = "PATH", num_args = 0..=1, default_missing_value = "__flag__")]
    dry_run: Option<String>,

    /// Show the installed version
    #[arg(short = 'v', long = "version", action = clap::ArgAction::SetTrue)]
    version: bool,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Export or import pimpt configuration
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
}

#[derive(Subcommand, Debug)]
enum ConfigAction {
    /// Export the current pimpt configuration to a JSON file
    Export { path: String },
    /// Import a pimpt configuration from a JSON file and apply it
    Import { path: String },
}

fn main() {
    let cli = Cli::parse();

    let result = (|| -> Result<(), String> {
        if cli.version {
            println!("pimpt {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        let dry_run_flag = cli.dry_run.as_deref() == Some("__flag__");
        let dry_run_path = cli
            .dry_run
            .as_deref()
            .filter(|v| *v != "__flag__")
            .map(|s| s.to_string());

        if let Some(path) = cli.apply {
            let options = pimpt::installer::ApplyOptions {
                dry_run: dry_run_flag || dry_run_path.is_some(),
                profile_index: None,
            };
            return pimpt::installer::run_non_interactive_installer(&path, &options);
        }
        if dry_run_flag && dry_run_path.is_none() {
            return Err(
                "--dry-run requires a config path, or use --apply <path> --dry-run".to_string(),
            );
        }
        if let Some(path) = dry_run_path {
            let options = pimpt::installer::ApplyOptions {
                dry_run: true,
                profile_index: None,
            };
            return pimpt::installer::run_non_interactive_installer(&path, &options);
        }
        if let Some(Commands::Config { action }) = cli.command {
            match action {
                ConfigAction::Export { path } => return pimpt::installer::export_config(&path),
                ConfigAction::Import { path } => {
                    let answers = pimpt::installer::import_config(&path)?;
                    let settings_path = pimpt::wtsettings::find_settings_path().ok_or_else(|| {
                        "Windows Terminal settings.json not found. Install Windows Terminal or open it once, then try again.".to_string()
                    })?;
                    let options = pimpt::installer::ApplyOptions {
                        dry_run: false,
                        profile_index: None,
                    };
                    return pimpt::installer::apply_answers(
                        &answers,
                        Some(&settings_path),
                        &options,
                    );
                }
            }
        }

        pimpt::ui::app::run_tui()
    })();

    if let Err(err) = result {
        eprintln!("pimpt failed:\n{}", err);
        std::process::exit(1);
    }
}
