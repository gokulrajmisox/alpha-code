//! Drive the official `agy acp --login` flow from the TUI. Antigravity chat runs
//! through `agy`, which owns its own sign-in, so alpha feeds it the pasted code.

use super::auth::auth_progress;
use super::{App, DisplayMessage, PendingLogin};
use crate::bus::{Bus, BusEvent, LoginCompleted};
use std::io::{BufRead, Read, Write};
use std::sync::mpsc;
use std::time::Duration;

enum SpawnOutcome {
    AuthUrl {
        url: String,
        input: mpsc::Sender<String>,
    },
    AlreadyAuthenticated {
        detail: String,
    },
}

fn is_active_unified_session(text: &str) -> bool {
    text.to_ascii_lowercase()
        .contains("unified google session is active")
}

impl App {
    /// Use the official CLI's login when available. Returns false to fall back.
    pub(super) fn try_start_antigravity_cli_login(&mut self) -> bool {
        let Some(cli) = crate::auth::antigravity::official_cli_path() else {
            return false;
        };
        match spawn(&cli) {
            Ok(SpawnOutcome::AuthUrl {
                url: auth_url,
                input,
            }) => {
                let browser_opened = Self::open_auth_browser(&auth_url);
                self.show_oauth_login_progress(
                    auth_progress::ANTIGRAVITY_LOGIN_TITLE,
                    "Antigravity",
                    None,
                    &auth_url,
                    browser_opened,
                    false,
                    "Paste authorization code or callback URL here",
                    "Sign in with Google, then paste the authorization code, or the full URL of the page you land on, here.\n",
                );
                self.set_status_notice("Login: antigravity waiting...");
                self.begin_pending_login(PendingLogin::AntigravityCli { input });
            }
            Ok(SpawnOutcome::AlreadyAuthenticated { detail }) => {
                self.set_status_notice("Login: antigravity ready");
                Bus::global().publish(BusEvent::LoginCompleted(LoginCompleted {
                    provider: "antigravity".to_string(),
                    success: true,
                    message: format!(
                        "Already signed in to Antigravity via your active unified Google session ({detail}). To switch Google accounts, run `agy login` in a terminal."
                    ),
                }));
            }
            Err(e) => {
                self.push_display_message(DisplayMessage::error(format!(
                    "Antigravity login could not start `agy acp --login`: {e}. Run it in a terminal instead."
                )));
                self.set_status_notice("Login: failed");
            }
        }
        true
    }

    pub(super) fn submit_agy_code(&mut self, tx: &mpsc::Sender<String>, input: &str) {
        self.pending_login = Some(PendingLogin::Exchanging {
            provider: "antigravity".to_string(),
        });
        self.set_status_notice("Login: exchanging...");
        if tx.send(input.trim().to_string()).is_err() {
            Bus::global().publish(BusEvent::LoginCompleted(LoginCompleted {
                provider: "antigravity".to_string(),
                success: false,
                message: "Antigravity login failed: agy login process exited".to_string(),
            }));
        }
        self.update_login_progress_exchange(auth_progress::ANTIGRAVITY_LOGIN_TITLE, None);
    }
}

/// Start the login process, returning either its OAuth URL and a channel for
/// the pasted code, or confirming that a unified Google session is already
/// active. Completion is published on the bus as `LoginCompleted`.
fn spawn(cli: &std::path::Path) -> anyhow::Result<SpawnOutcome> {
    let mut child = alpha_env::command(cli)
        .args(["acp", "--login"])
        .env("BROWSER", "true")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| anyhow::anyhow!("no stdin"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| anyhow::anyhow!("no stdout"))?;
    let mut stderr = child.stderr.take();
    let (url_tx, url_rx) = mpsc::channel::<String>();
    let (out_tx, out_rx) = mpsc::channel::<String>();
    let reader = std::thread::spawn(move || read_output(stdout, url_tx, out_tx));
    let url = match url_rx.recv_timeout(Duration::from_secs(15)) {
        Ok(url) => url,
        Err(recv_err) => {
            drop(stdin);
            if (matches!(recv_err, mpsc::RecvTimeoutError::Timeout)
                || matches!(child.try_wait(), Ok(None)))
                && let Err(e) = child.kill()
            {
                crate::logging::info(&format!("agy login kill failed: {e}"));
            }
            let _ = child.wait();
            let _ = reader.join();
            let mut err = String::new();
            if let Some(mut child_stderr) = stderr.take()
                && let Err(error) = child_stderr.read_to_string(&mut err)
            {
                crate::logging::info(&format!("agy login stderr read failed: {error}"));
            }
            let out: Vec<String> = out_rx.try_iter().collect();
            let lines: Vec<&str> = out
                .iter()
                .map(String::as_str)
                .chain(err.lines().map(str::trim))
                .filter(|l| !l.is_empty())
                .collect();
            let detail = lines.last().copied().unwrap_or("").to_string();
            let combined = lines.join("\n");
            if is_active_unified_session(&combined) {
                return Ok(SpawnOutcome::AlreadyAuthenticated { detail });
            }
            if !detail.is_empty() {
                anyhow::bail!("{detail}");
            }
            anyhow::bail!("agy did not print a login URL");
        }
    };
    let (code_tx, code_rx) = mpsc::channel::<String>();
    std::thread::spawn(move || finish(child, stdin, stderr, code_rx, out_rx));
    Ok(SpawnOutcome::AuthUrl {
        url,
        input: code_tx,
    })
}

fn read_output(
    stdout: std::process::ChildStdout,
    url_tx: mpsc::Sender<String>,
    out_tx: mpsc::Sender<String>,
) {
    read_output_lines(std::io::BufReader::new(stdout), url_tx, out_tx);
}

fn read_output_lines<R: BufRead>(
    reader: R,
    url_tx: mpsc::Sender<String>,
    out_tx: mpsc::Sender<String>,
) {
    let mut sent = false;
    for line in reader.lines().map_while(Result::ok) {
        let t = line.trim();
        let msg = if !sent && t.starts_with("https://") {
            sent = true;
            url_tx.send(t.to_string())
        } else if !t.is_empty() && !t.starts_with("Then paste") {
            out_tx.send(t.to_string())
        } else {
            Ok(())
        };
        if msg.is_err() {
            break;
        }
    }
}

fn finish(
    mut child: std::process::Child,
    mut stdin: std::process::ChildStdin,
    stderr: Option<std::process::ChildStderr>,
    code_rx: mpsc::Receiver<String>,
    out_rx: mpsc::Receiver<String>,
) {
    let result = match code_rx.recv_timeout(Duration::from_secs(900)) {
        Ok(code) => writeln!(stdin, "{}", code.trim()).and_then(|()| stdin.flush()),
        Err(_) => child
            .kill()
            .and(Err(std::io::Error::other("login cancelled or timed out"))),
    };
    drop(stdin);
    let status = child.wait();
    let mut err = String::new();
    if let Some(mut stderr) = stderr
        && let Err(error) = stderr.read_to_string(&mut err)
    {
        crate::logging::info(&format!("agy login stderr read failed: {error}"));
    }
    let out: Vec<String> = out_rx.try_iter().collect();
    let detail = out
        .iter()
        .map(String::as_str)
        .chain(err.lines().map(str::trim))
        .rfind(|l| !l.is_empty())
        .unwrap_or("")
        .to_string();
    let ok = result.is_ok() && status.as_ref().is_ok_and(|s| s.success());
    let message = if ok {
        format!("Successfully logged in to Antigravity via the official agy CLI. {detail}")
    } else if detail.is_empty() {
        format!(
            "Antigravity login failed: {}",
            result
                .err()
                .map_or("agy exited with an error".into(), |e| e.to_string())
        )
    } else {
        format!("Antigravity login failed: {detail}")
    };
    Bus::global().publish(BusEvent::LoginCompleted(LoginCompleted {
        provider: "antigravity".to_string(),
        success: ok,
        message: message.trim().to_string(),
    }));
}

#[cfg(test)]
mod tests {
    use super::{is_active_unified_session, read_output_lines};
    use std::io::Cursor;
    use std::sync::mpsc;

    #[test]
    fn detects_active_unified_google_session_case_insensitively() {
        assert!(is_active_unified_session(
            "unified Google session is active; run 'agy login' to sign in again"
        ));
        assert!(is_active_unified_session(
            "INFO: UNIFIED GOOGLE SESSION IS ACTIVE"
        ));
        assert!(!is_active_unified_session("network unreachable"));
        assert!(!is_active_unified_session(""));
    }

    #[test]
    fn read_output_forwards_pre_url_diagnostics_when_no_url_is_printed() {
        let input = Cursor::new(
            "\n  unified Google session is active; run 'agy login' to sign in again  \nThen paste code\n",
        );
        let (url_tx, url_rx) = mpsc::channel();
        let (out_tx, out_rx) = mpsc::channel();

        read_output_lines(input, url_tx, out_tx);

        assert!(url_rx.try_recv().is_err());
        let lines: Vec<String> = out_rx.try_iter().collect();
        assert_eq!(
            lines,
            vec!["unified Google session is active; run 'agy login' to sign in again"]
        );
    }

    #[test]
    fn read_output_sends_url_and_post_url_lines() {
        let input = Cursor::new(
            "Starting login...\nhttps://accounts.google.com/o/oauth2/auth?x=1\nThen paste code\nWaiting for callback\n",
        );
        let (url_tx, url_rx) = mpsc::channel();
        let (out_tx, out_rx) = mpsc::channel();

        read_output_lines(input, url_tx, out_tx);

        assert_eq!(
            url_rx.try_recv().unwrap(),
            "https://accounts.google.com/o/oauth2/auth?x=1"
        );
        let lines: Vec<String> = out_rx.try_iter().collect();
        assert_eq!(lines, vec!["Starting login...", "Waiting for callback"]);
    }
}
