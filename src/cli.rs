//! Command-line interface: argument parsing and dispatch only.

use std::path::PathBuf;

use clap::Parser;

/// Keep a CV as data; render it, export it, and serve it over MCP.
#[derive(Debug, Parser)]
#[command(version, long_about = None)]
pub struct Cli {
    /// The data folder. Overrides `$VITAE_DIR` and the config file.
    #[arg(long, global = true, value_name = "DIR")]
    pub data: Option<PathBuf>,

    /// Do not run the hooks configured in `vitae.toml` after a change.
    #[arg(long, global = true)]
    pub no_hooks: bool,
}

/// Runs the command the user asked for.
///
/// # Errors
///
/// Returns an error when the command fails; the binary prints it and exits
/// non-zero.
#[expect(
    unused_variables,
    reason = "no subcommands to dispatch until build step 2"
)]
pub fn run(cli: &Cli) -> anyhow::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cli_debug_assert() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    #[test]
    fn test_cli_parses_data_flag() {
        let cli = Cli::try_parse_from(["vitae", "--data", "/tmp/cv"]).unwrap();
        assert_eq!(cli.data, Some(PathBuf::from("/tmp/cv")));
        assert!(!cli.no_hooks);
    }

    #[test]
    fn test_cli_parses_no_hooks_flag() {
        let cli = Cli::try_parse_from(["vitae", "--no-hooks"]).unwrap();
        assert!(cli.no_hooks);
        assert_eq!(cli.data, None);
    }
}
