//! Language of command-line output, checked with the real binary.
//!
//! The other command-line suites compile only on Unix. These checks run on every
//! platform; each command starts no server and reads only an isolated
//! configuration directory.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

/// Owns a unique configuration directory; only child CLIs receive its environment.
struct CliLanguageConfig {
    root: PathBuf,
}

impl CliLanguageConfig {
    fn new() -> Self {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "herdr-cli-language-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_micros(),
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        Self { root }
    }

    /// Runs a command under the requested language with no configuration file.
    fn run(&self, language: &str, args: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_herdr"));
        command
            .args(args)
            .current_dir(&self.root)
            .env("XDG_CONFIG_HOME", &self.root)
            .env("XDG_STATE_HOME", &self.root)
            // The binary follows the OS language when the config names none.
            .env("HERDR_LANGUAGE", language);
        for name in [
            "HERDR_SOCKET_PATH",
            "HERDR_CLIENT_SOCKET_PATH",
            "HERDR_CONFIG_PATH",
            "HERDR_SESSION",
            "HERDR_WORKSPACE",
            "HERDR_TAB",
            "HERDR_PANE",
            "HERDR_TERMINAL",
            "HERDR_STARTUP_CWD",
        ] {
            command.env_remove(name);
        }
        command.output().expect("run the herdr binary")
    }
}

impl Drop for CliLanguageConfig {
    fn drop(&mut self) {
        // Cleanup must not cause a second panic if a test assertion failed.
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn remote_api_bridge_check_keeps_its_protocol_identifier_in_every_language() {
    let config = CliLanguageConfig::new();
    for language in ["en", "zh"] {
        let output = config.run(language, &["remote-api-bridge", "--check"]);
        assert_eq!(
            output.status.code(),
            Some(0),
            "language={language} stdout={} stderr={}",
            stdout(&output),
            stderr(&output)
        );
        // Scripts compare this identifier, so it is never translated.
        assert_eq!(
            stdout(&output),
            "herdr-api-bridge-v1\n",
            "language={language}"
        );
        assert_eq!(stderr(&output), "", "language={language}");
    }
}

#[test]
fn completion_unknown_shell_reports_in_the_requested_language() {
    let config = CliLanguageConfig::new();
    let english = config.run("en", &["completion", "nosuchshell"]);
    assert_eq!(english.status.code(), Some(2), "{}", stderr(&english));
    assert_eq!(
        stderr(&english).lines().next(),
        Some("unknown shell: nosuchshell")
    );

    // Chinese keeps the English words and adds a note after them.
    let chinese = config.run("zh", &["completion", "nosuchshell"]);
    assert_eq!(chinese.status.code(), Some(2), "{}", stderr(&chinese));
    assert_eq!(
        stderr(&chinese).lines().next(),
        Some("unknown shell: nosuchshell（未知的 shell：nosuchshell）")
    );
    let rest = |output: &Output| {
        stderr(output)
            .lines()
            .skip(1)
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    assert_eq!(rest(&chinese), rest(&english));
}

#[test]
fn agent_explain_missing_file_reports_in_the_requested_language() {
    let config = CliLanguageConfig::new();
    let missing = config.root.join("missing-transcript.txt");
    let args = [
        "agent",
        "explain",
        "--file",
        missing.to_str().unwrap(),
        "--agent",
        "x",
    ];
    let english = config.run("en", &args);
    assert_eq!(english.status.code(), Some(1), "{}", stderr(&english));
    let response: serde_json::Value = serde_json::from_str(&stderr(&english)).unwrap();
    assert_eq!(response["error"]["code"], "agent_explain_file_read_failed");
    let message = response["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with(&format!(
            "failed to read agent explain file {}: ",
            missing.display()
        )),
        "{message}"
    );

    let chinese = config.run("zh", &args);
    assert_eq!(chinese.status.code(), Some(1), "{}", stderr(&chinese));
    let response: serde_json::Value = serde_json::from_str(&stderr(&chinese)).unwrap();
    assert_eq!(response["error"]["code"], "agent_explain_file_read_failed");
    let message = response["error"]["message"].as_str().unwrap();
    // The text of the operating system error follows the system language,
    // so the check ends with the translated description of the problem.
    assert!(
        message.starts_with(&format!(
            "failed to read agent explain file {}（读取编程助手 explain 文件 {} 失败）: ",
            missing.display(),
            missing.display()
        )),
        "{message}"
    );
}
