//! Mapping from parsed CLI arguments to an initial process title.
//!
//! This logic depends on the clap `Args`/`Command` types defined in `cli`, so
//! it lives in the CLI layer. The low-level title-setting primitives it uses
//! (`compact_process_title`, `session_name`, `set_title`) live in the
//! `process_title` core module.

use crate::cli::args::{AmbientCommand, Args, Command};
use crate::process_title::{compact_process_title, session_name, set_title};

pub(crate) fn initial_title(args: &Args) -> String {
    match &args.command {
        Some(Command::Serve { .. }) => "alpha:server".to_string(),
        Some(Command::Acp) => "alpha acp".to_string(),
        Some(Command::Server { .. }) => "alpha server".to_string(),
        Some(Command::Connect) => "alpha:client".to_string(),
        #[cfg(unix)]
        Some(Command::ApiBridge { .. }) => "alpha api-bridge".to_string(),
        Some(Command::Run { .. }) => "alpha run".to_string(),
        Some(Command::Login { .. }) => "alpha login".to_string(),
        Some(Command::Account { .. }) => "alpha account".to_string(),
        Some(Command::Mobile { .. }) => "alpha mobile".to_string(),
        Some(Command::Mcp { .. }) => "alpha mcp".to_string(),
        Some(Command::Repl) => "alpha repl".to_string(),
        Some(Command::Update { .. }) => "alpha update".to_string(),
        Some(Command::Version { .. }) => "alpha version".to_string(),
        Some(Command::Usage { .. }) => "alpha usage".to_string(),
        Some(Command::Telemetry(_)) => "alpha telemetry".to_string(),
        Some(Command::SelfDev { .. }) => "alpha:selfdev".to_string(),
        Some(Command::Debug { .. }) => "alpha debug".to_string(),
        Some(Command::Auth(_)) => "alpha auth".to_string(),
        Some(Command::Provider(_)) => "alpha provider".to_string(),
        Some(Command::Memory(_)) => "alpha memory".to_string(),
        Some(Command::Session(_)) => "alpha session".to_string(),
        Some(Command::Ambient(subcommand)) => match subcommand {
            AmbientCommand::RunVisible => "alpha ambient visible".to_string(),
            _ => "alpha ambient".to_string(),
        },
        Some(Command::Cloud(_)) => "alpha cloud".to_string(),
        Some(Command::Pair { .. }) => "alpha pair".to_string(),
        Some(Command::Permissions) => "alpha permissions".to_string(),
        Some(Command::Transcript { .. }) => "alpha transcript".to_string(),
        Some(Command::Companion { .. }) => "alpha companion".to_string(),
        Some(Command::Dictate { .. }) => "alpha dictate".to_string(),
        Some(Command::SetupHotkey {
            listen_macos_hotkey,
            notify_cli_launch,
            listen_windows_hotkey,
            uninstall,
        }) => {
            if *listen_macos_hotkey || *listen_windows_hotkey {
                "alpha hotkey listener".to_string()
            } else if notify_cli_launch.is_some() {
                "alpha shortcut reminder".to_string()
            } else if *uninstall {
                "alpha hotkey uninstall".to_string()
            } else {
                "alpha hotkey setup".to_string()
            }
        }
        Some(Command::Browser { .. }) => "alpha browser".to_string(),
        Some(Command::Replay { .. }) => "alpha replay".to_string(),
        Some(Command::Model(_)) => "alpha model".to_string(),
        Some(Command::ProviderTestCoverage { .. }) => "alpha provider-test-coverage".to_string(),
        Some(Command::ProviderDoctor { .. }) => "alpha provider-doctor".to_string(),
        Some(Command::AuthTest { .. }) => "alpha auth-test".to_string(),
        Some(Command::Restart { .. }) => "alpha restart".to_string(),
        Some(Command::Menubar { .. }) => "alpha menubar".to_string(),
        Some(Command::SetupLauncher) => "alpha setup-launcher".to_string(),
        Some(Command::Vision { .. }) => "alpha vision".to_string(),
        None => {
            if let Some(resume) = args.resume.as_deref().filter(|resume| !resume.is_empty()) {
                let prefix = if crate::cli::selfdev::client_selfdev_requested() {
                    "alpha:d:"
                } else {
                    "alpha:c:"
                };
                compact_process_title(prefix, Some(&session_name(resume)))
            } else if crate::cli::selfdev::client_selfdev_requested() {
                "alpha:selfdev".to_string()
            } else {
                "alpha:client".to_string()
            }
        }
    }
}

pub(crate) fn set_initial_title(args: &Args) {
    set_title(initial_title(args));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::lock_test_env;
    use clap::Parser;

    const SELFDEV_ENV: &str = alpha_selfdev_types::CLIENT_SELFDEV_ENV;

    fn with_selfdev_env_removed<T>(f: impl FnOnce() -> T) -> T {
        let _guard = lock_test_env();
        let previous = alpha_env::var_os(SELFDEV_ENV);
        crate::env::remove_var(SELFDEV_ENV);
        let result = f();
        if let Some(value) = previous {
            crate::env::set_var(SELFDEV_ENV, value);
        }
        result
    }

    #[test]
    fn initial_title_labels_server() {
        with_selfdev_env_removed(|| {
            let args = Args::parse_from(["alpha", "serve"]);
            assert_eq!(initial_title(&args), "alpha:server");
        });
    }

    #[test]
    fn initial_title_labels_resume_client_with_short_name() {
        with_selfdev_env_removed(|| {
            let args = Args::parse_from(["alpha", "--resume", "session_fox_123"]);
            assert_eq!(initial_title(&args), "alpha:c:fox");
        });
    }

    #[test]
    fn initial_title_labels_selfdev_command() {
        with_selfdev_env_removed(|| {
            let args = Args::parse_from(["alpha", "self-dev"]);
            assert_eq!(initial_title(&args), "alpha:selfdev");
        });
    }

    #[test]
    fn initial_title_labels_windows_hotkey_listener() {
        let args = Args::parse_from(["alpha", "setup-hotkey", "--listen-windows-hotkey"]);
        assert_eq!(initial_title(&args), "alpha hotkey listener");
    }

    #[test]
    fn initial_title_labels_hotkey_uninstall() {
        let args = Args::parse_from(["alpha", "setup-hotkey", "--uninstall"]);
        assert_eq!(initial_title(&args), "alpha hotkey uninstall");
    }
}
