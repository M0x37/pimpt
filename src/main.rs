use clap::{Parser, Subcommand};

#[derive(Parser, Debug)]
#[command(
    name = "pimpt",
    version,
    about = "Interactive Windows Terminal setup assistant"
)]
struct Cli {
    /// Apply settings non-interactively from a JSON config file
    #[arg(long, value_name = "PATH")]
    apply: Option<String>,

    /// Preview changes without writing (use with --apply or --dry-run <path>)
    #[arg(long, value_name = "PATH", conflicts_with = "apply")]
    dry_run: Option<String>,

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
        if let Some(path) = cli.apply {
            let options = pimpt::installer::ApplyOptions {
                dry_run: false,
                profile_index: None,
            };
            return pimpt::installer::run_non_interactive_installer(&path, &options);
        }
        if let Some(path) = cli.dry_run {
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
                    let settings_path = pimpt::wtsettings::find_settings_path();
                    let options = pimpt::installer::ApplyOptions {
                        dry_run: false,
                        profile_index: None,
                    };
                    return pimpt::installer::apply_answers(
                        &answers,
                        settings_path.as_deref(),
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
