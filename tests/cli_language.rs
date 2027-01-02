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

    fn command(&self, language: &str, args: &[&str]) -> Command {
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
        command
    }

    /// Runs a command under the requested language with no configuration file.
    fn run(&self, language: &str, args: &[&str]) -> Output {
        self.command(language, args)
            .output()
            .expect("run the herdr binary")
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
    // The synopsis stays as it is; only the leading word of a usage line
    // follows the language.
    assert_eq!(
        rest(&english),
        ["usage: herdr completion <bash|elvish|fish|powershell|zsh>"]
    );
    assert_eq!(
        rest(&chinese),
        ["用法：herdr completion <bash|elvish|fish|powershell|zsh>"]
    );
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

#[test]
fn machine_add_usage_and_main_help_log_summary_follow_language() {
    let config = CliLanguageConfig::new();

    let add_en = config.run("en", &["machine", "add"]);
    assert_eq!(add_en.status.code(), Some(2), "{}", stderr(&add_en));
    assert_eq!(
        stderr(&add_en).trim(),
        "usage: herdr machine add <ssh-target> [--label <label>] [--remote-session <name>]"
    );

    let add_zh = config.run("zh", &["machine", "add"]);
    assert_eq!(add_zh.status.code(), Some(2), "{}", stderr(&add_zh));
    assert_eq!(
        stderr(&add_zh).trim(),
        "用法：herdr machine add <ssh-target> [--label <label>] [--remote-session <name>]"
    );

    let help_en = config.run("en", &["--help"]);
    assert_eq!(help_en.status.code(), Some(0), "{}", stderr(&help_en));
    assert!(
        stdout(&help_en).contains("(plus herdr-client.log, herdr-server.log)"),
        "{}",
        stdout(&help_en)
    );

    let help_zh = config.run("zh", &["--help"]);
    assert_eq!(help_zh.status.code(), Some(0), "{}", stderr(&help_zh));
    assert!(
        stdout(&help_zh).contains("（另含 herdr-client.log、herdr-server.log）"),
        "{}",
        stdout(&help_zh)
    );
    assert!(
        !stdout(&help_zh).contains("plus herdr-client.log"),
        "{}",
        stdout(&help_zh)
    );
}

#[test]
fn channel_set_preview_is_rejected_cleanly_without_writing_config() {
    let config = CliLanguageConfig::new();

    let en = config.run("en", &["channel", "set", "preview"]);
    assert_eq!(en.status.code(), Some(1), "{}", stderr(&en));
    assert_eq!(
        stderr(&en).trim(),
        "preview channel is not published by this fork; use the stable channel instead."
    );

    let zh = config.run("zh", &["channel", "set", "preview"]);
    assert_eq!(zh.status.code(), Some(1), "{}", stderr(&zh));
    assert_eq!(
        stderr(&zh).trim(),
        "preview channel is not published by this fork; use the stable channel instead.（本仓库未发布预览通道版本，请改用 stable 稳定通道。）"
    );

    assert!(!config.root.join("herdr-dev").join("config.toml").exists());
    assert!(!config.root.join("herdr").join("config.toml").exists());
}

#[test]
fn invalid_launch_arguments_fail_before_starting_a_client() {
    let config = CliLanguageConfig::new();
    let path = config.root.join("gui.toml");
    fs::write(&path, "[ui]\nmode = \"gui\"\n").unwrap();

    let cases: &[(&[&str], &str)] = &[
        (&["--gui=false"], "unknown option: --gui=false"),
        (&["--tui="], "unknown option: --tui="),
        (&["--version=json"], "unknown option: --version=json"),
        (&["--tui", "status"], "unexpected argument: status"),
        (&["client", "--gui=1"], "unknown option: --gui=1"),
        (&["client", "--typo"], "unknown option: --typo"),
    ];
    for &(args, expected) in cases {
        for language in ["en", "zh"] {
            // Even a regression must not open a window or start a server.
            let output = config
                .command(language, args)
                .env("HERDR_CONFIG_PATH", &path)
                .env("HERDR_DISABLE_GUI", "1")
                .env("HERDR_ENV", "1")
                .output()
                .unwrap();
            let err = stderr(&output);
            assert_eq!(output.status.code(), Some(2), "{args:?}: {err}");
            assert!(output.stdout.is_empty(), "{args:?}: {}", stdout(&output));
            let mut lines = err.lines();
            let first = lines.next().unwrap_or_default();
            let hint = lines.next().unwrap_or_default();
            assert!(hint.starts_with("run 'herdr --help' for usage"), "{err}");
            if language == "en" {
                assert_eq!(first, expected, "{args:?}");
            } else {
                assert!(hint.contains("运行 'herdr --help' 查看用法"), "{err}");
                assert!(first.starts_with(expected), "{args:?}: {err}");
                assert!(
                    first.contains("未知的选项") || first.contains("多余的参数"),
                    "{err}"
                );
            }
        }
    }
}

#[test]
fn gui_flag_fails_cleanly_in_non_graphical_environment_and_rejects_conflict() {
    let config = CliLanguageConfig::new();
    let run_with_env = |language: &str, disable_gui: bool, args: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_herdr"));
        command
            .args(args)
            .current_dir(&config.root)
            .env("XDG_CONFIG_HOME", &config.root)
            .env("XDG_STATE_HOME", &config.root)
            .env("HERDR_LANGUAGE", language);
        if disable_gui {
            command.env("HERDR_DISABLE_GUI", "1");
        } else {
            command.env_remove("HERDR_DISABLE_GUI");
        }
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
    };

    // A CLI-only build rejects GUI mode before consulting HERDR_DISABLE_GUI.
    let (gui_error_en, gui_error_zh, disable_settings): (_, _, &[bool]) = if cfg!(feature = "gui") {
        (
            "herdr: gui mode is disabled by HERDR_DISABLE_GUI",
            "herdr: gui mode is disabled by HERDR_DISABLE_GUI（图形界面模式已被环境变量 HERDR_DISABLE_GUI 禁用）",
            &[true],
        )
    } else {
        (
            "herdr: gui mode is not included in this build",
            "herdr: gui mode is not included in this build（当前构建未包含图形界面模式）",
            &[true, false],
        )
    };
    for (language, expected) in [("en", gui_error_en), ("zh", gui_error_zh)] {
        for &disabled in disable_settings {
            let gui = run_with_env(language, disabled, &["--gui"]);
            assert_eq!(gui.status.code(), Some(1), "{}", stderr(&gui));
            assert_eq!(stderr(&gui).trim(), expected);
        }
    }
    // Preflight must reject before creating server directories or sockets.
    assert!(!config.root.join("herdr-dev").exists());

    let conflict_en = run_with_env("en", false, &["--gui", "--tui"]);
    assert_eq!(
        conflict_en.status.code(),
        Some(2),
        "{}",
        stderr(&conflict_en)
    );
    assert!(
        stderr(&conflict_en).contains("cannot combine --gui and --tui"),
        "{}",
        stderr(&conflict_en)
    );

    let conflict_zh = run_with_env("zh", false, &["--gui", "--tui"]);
    assert_eq!(
        conflict_zh.status.code(),
        Some(2),
        "{}",
        stderr(&conflict_zh)
    );
    assert!(
        stderr(&conflict_zh).contains("不能同时使用 --gui 和 --tui"),
        "{}",
        stderr(&conflict_zh)
    );

    let help_zh = config.run("zh", &["--help"]);
    assert_eq!(help_zh.status.code(), Some(0), "{}", stderr(&help_zh));
    assert!(stdout(&help_zh).contains("--gui"), "{}", stdout(&help_zh));
    assert!(stdout(&help_zh).contains("--tui"), "{}", stdout(&help_zh));
    assert!(
        stdout(&help_zh).contains("启动原生图形界面窗口"),
        "{}",
        stdout(&help_zh)
    );

    let default_cfg = config.run("en", &["--default-config"]);
    assert_eq!(
        default_cfg.status.code(),
        Some(0),
        "{}",
        stderr(&default_cfg)
    );
    let default_cfg_out = stdout(&default_cfg);
    assert!(
        default_cfg_out.contains("# mode = \"tui\""),
        "{default_cfg_out}"
    );
    assert!(default_cfg_out.contains("# [ui.gui]"), "{default_cfg_out}");
    assert!(
        default_cfg_out.contains("# switch_display_mode = \"prefix+shift+u\""),
        "{default_cfg_out}"
    );

    let default_cfg_zh = config.run("zh", &["--default-config"]);
    assert_eq!(
        default_cfg_zh.status.code(),
        Some(0),
        "{}",
        stderr(&default_cfg_zh)
    );
    let default_cfg_zh_out = stdout(&default_cfg_zh);
    assert!(
        default_cfg_zh_out.contains("# herdr 配置文件")
            && default_cfg_zh_out.contains("# mode = \"tui\"")
            && default_cfg_zh_out.contains("# [ui.gui]"),
        "{default_cfg_zh_out}"
    );
    assert!(
        stdout(&help_zh).contains("主页：    https://cnb.cool/boris007/herdr"),
        "{}",
        stdout(&help_zh)
    );

    let cfg_path = config.root.join("gui-default.toml");
    std::fs::write(&cfg_path, "[ui]\nmode = \"gui\"\n").expect("write gui mode config");
    let mut cfg_gui_cmd = Command::new(env!("CARGO_BIN_EXE_herdr"));
    cfg_gui_cmd
        .env("HERDR_CONFIG_PATH", &cfg_path)
        .env("XDG_STATE_HOME", &config.root)
        .env("HERDR_LANGUAGE", "en")
        .env("HERDR_DISABLE_GUI", "1")
        .env_remove("HERDR_SOCKET_PATH")
        .env_remove("HERDR_CLIENT_SOCKET_PATH")
        .env_remove("HERDR_SESSION");
    let cfg_gui_out = cfg_gui_cmd.output().expect("run herdr with ui.mode=gui");
    assert_eq!(
        cfg_gui_out.status.code(),
        Some(1),
        "{}",
        stderr(&cfg_gui_out)
    );
    assert_eq!(stderr(&cfg_gui_out).trim(), gui_error_en);
    assert!(!config.root.join("herdr-dev").exists());
}

#[cfg(all(target_os = "linux", feature = "gui"))]
#[test]
fn unreachable_display_fails_before_contacting_the_server() {
    use std::os::unix::net::UnixListener;

    let config = CliLanguageConfig::new();
    // A listener catches an early server probe without starting a real daemon on regression.
    let listener = UnixListener::bind(config.root.join("probe-client.sock")).unwrap();
    listener.set_nonblocking(true).unwrap();
    let path = config.root.join("gui.toml");

    for (language, variable, args) in [
        ("en", "DISPLAY", &["--gui"][..]),
        ("zh", "WAYLAND_DISPLAY", &[][..]),
    ] {
        if args.is_empty() {
            fs::write(&path, "[ui]\nmode = \"gui\"\n").unwrap();
        }
        let output = Command::new(env!("CARGO_BIN_EXE_herdr"))
            .args(args)
            .current_dir(&config.root)
            .env_clear()
            .env("HOME", &config.root)
            .env("XDG_CONFIG_HOME", &config.root)
            .env("XDG_RUNTIME_DIR", &config.root)
            .env("HERDR_CONFIG_PATH", &path)
            .env("HERDR_SOCKET_PATH", config.root.join("probe.sock"))
            .env("HERDR_LANGUAGE", language)
            .env(variable, "unreachable-display")
            .output()
            .expect("run herdr with an unreachable display");
        let error = stderr(&output);
        assert_eq!(output.status.code(), Some(1), "{error}");
        assert!(
            matches!(listener.accept(), Err(err) if err.kind() == std::io::ErrorKind::WouldBlock),
            "{variable}: client probed the server before rejecting the display: {error}"
        );
        assert!(
            error.starts_with("herdr: failed to initialize graphical event loop"),
            "{error}"
        );
        assert_eq!(error.contains("初始化图形事件循环失败"), language == "zh");
    }
    assert!(!config.root.join("herdr-dev").exists());
    assert!(!config.root.join("herdr").exists());
}

#[cfg(all(target_os = "linux", feature = "gui"))]
#[test]
#[ignore = "requires xvfb-run and xauth for a private 16-bit X11 display"]
fn unsupported_gui_surface_fails_before_contacting_the_server() {
    use std::os::unix::net::UnixListener;

    let config = CliLanguageConfig::new();
    let listener = UnixListener::bind(config.root.join("probe-client.sock")).unwrap();
    listener.set_nonblocking(true).unwrap();

    let state = config.root.join("state");
    let app = if cfg!(debug_assertions) {
        "herdr-dev"
    } else {
        "herdr"
    };
    let geometry = state.join(app).join("gui-window.json");
    fs::create_dir_all(geometry.parent().unwrap()).unwrap();
    let saved = r#"{ "width": 640, "height": 480 }"#;
    fs::write(&geometry, saved).unwrap();

    // X11 and the window work, but softbuffer cannot draw on this 16-bit visual.
    let output = Command::new("xvfb-run")
        .args(["-a", "-s", "-screen 0 800x600x16 -nolisten tcp"])
        .arg(env!("CARGO_BIN_EXE_herdr"))
        .arg("--gui")
        .current_dir(&config.root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("HOME", &config.root)
        .env("XDG_CONFIG_HOME", &config.root)
        .env("XDG_STATE_HOME", state)
        .env("XDG_RUNTIME_DIR", &config.root)
        .env("HERDR_SOCKET_PATH", config.root.join("probe.sock"))
        .env("HERDR_LANGUAGE", "en")
        .output()
        .expect("run herdr under xvfb-run");
    // Some xvfb-run versions merge the child's stderr into stdout.
    let error = format!("{}{}", stdout(&output), stderr(&output));
    assert_eq!(output.status.code(), Some(1), "{error}");
    assert!(
        matches!(listener.accept(), Err(err) if err.kind() == std::io::ErrorKind::WouldBlock),
        "client probed the server before creating the drawing surface: {error}"
    );
    assert!(
        error.starts_with("herdr: failed to create GUI drawing surface"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(geometry).unwrap(), saved);
    assert!(!config.root.join("herdr-dev").exists());
    assert!(!config.root.join("herdr").exists());
}

#[test]
fn portable_marker_redirects_config_and_logs_beside_binary_unless_xdg_overrides() {
    let dir = CliLanguageConfig::new();
    let exe_name = if cfg!(windows) { "herdr.exe" } else { "herdr" };
    let portable_exe = dir.root.join(exe_name);
    let source_exe = std::path::Path::new(env!("CARGO_BIN_EXE_herdr"));
    if std::fs::hard_link(source_exe, &portable_exe).is_err() {
        std::fs::copy(source_exe, &portable_exe).expect("copy herdr binary for portable test");
    }
    std::fs::write(dir.root.join("herdr.portable"), b"").expect("write portable marker");

    let mut cmd = Command::new(&portable_exe);
    cmd.arg("--help")
        .env("HERDR_LANGUAGE", "en")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("XDG_STATE_HOME")
        .env_remove("HERDR_CONFIG_PATH")
        .env_remove("HERDR_SESSION");
    let out = cmd.output().expect("run portable herdr --help");
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let expected_cfg = dir
        .root
        .join("data")
        .join("config")
        .join(if cfg!(debug_assertions) {
            "herdr-dev"
        } else {
            "herdr"
        })
        .join("config.toml");
    let text = stdout(&out);
    assert!(
        text.contains(&expected_cfg.display().to_string()),
        "expected {expected_cfg:?} in:\n{text}"
    );

    // Empty inherited variables are unset by the XDG convention. They must not
    // redirect the portable config to a directory under the launch project.
    let project = dir.root.join("unrelated-working-directory");
    fs::create_dir(&project).unwrap();
    let empty = cmd
        .current_dir(&project)
        .env("XDG_CONFIG_HOME", "")
        .env("XDG_STATE_HOME", "")
        .output()
        .expect("run portable herdr with empty XDG values");
    assert!(empty.status.success(), "{}", stderr(&empty));
    assert!(stdout(&empty).contains(&expected_cfg.display().to_string()));
    assert!(fs::read_dir(project).unwrap().next().is_none());

    let xdg_override = dir.root.join("xdg-custom");
    let mut override_cmd = Command::new(&portable_exe);
    override_cmd
        .arg("--help")
        .env("HERDR_LANGUAGE", "en")
        .env("XDG_CONFIG_HOME", &xdg_override)
        .env_remove("HERDR_CONFIG_PATH")
        .env_remove("HERDR_SESSION");
    let override_out = override_cmd
        .output()
        .expect("run portable herdr with XDG_CONFIG_HOME");
    assert_eq!(
        override_out.status.code(),
        Some(0),
        "{}",
        stderr(&override_out)
    );
    let override_cfg = xdg_override
        .join(if cfg!(debug_assertions) {
            "herdr-dev"
        } else {
            "herdr"
        })
        .join("config.toml");
    let override_text = stdout(&override_out);
    assert!(
        override_text.contains(&override_cfg.display().to_string()),
        "expected {override_cfg:?} in:\n{override_text}"
    );
}

#[cfg(windows)]
#[test]
fn windows_portable_install_refuses_self_update_in_both_languages() {
    let dir = CliLanguageConfig::new();
    let portable_exe = dir.root.join("herdr.exe");
    let source_exe = std::path::Path::new(env!("CARGO_BIN_EXE_herdr"));
    if std::fs::hard_link(source_exe, &portable_exe).is_err() {
        std::fs::copy(source_exe, &portable_exe).expect("copy herdr binary");
    }
    std::fs::write(dir.root.join("herdr.portable"), b"").expect("write portable marker");

    for (lang, expected) in [
        (
            "en",
            "self-update is disabled for Windows portable installs",
        ),
        ("zh", "Windows 便携版已禁用自动更新"),
    ] {
        let mut cmd = Command::new(&portable_exe);
        cmd.arg("update")
            .env("HERDR_LANGUAGE", lang)
            .env_remove("HERDR_CONFIG_PATH")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_STATE_HOME")
            .env_remove("HERDR_SESSION");
        let out = cmd.output().expect("run portable herdr update");
        assert_eq!(out.status.code(), Some(1), "{lang}: {}", stderr(&out));
        let err = stderr(&out);
        assert!(
            err.contains(expected)
                && err.contains("herdr.portable")
                && err.contains("herdr.exe server stop")
                && err.contains("herdr-portable.cmd server stop"),
            "{lang} unexpected stderr:\n{err}"
        );
    }
}

#[cfg(windows)]
#[test]
fn channel_set_stable_preserves_multiline_strings_and_updates_quoted_update_table() {
    let dir = CliLanguageConfig::new();
    let portable_exe = dir.root.join("herdr.exe");
    let source_exe = std::path::Path::new(env!("CARGO_BIN_EXE_herdr"));
    if std::fs::hard_link(source_exe, &portable_exe).is_err() {
        std::fs::copy(source_exe, &portable_exe).expect("copy herdr binary");
    }
    std::fs::write(dir.root.join("herdr.portable"), b"").expect("write portable marker");

    let cfg_path = dir.root.join("quoted-config.toml");
    std::fs::write(&cfg_path, "[\"update\"]\nchannel = \"preview\"\n").expect("write quoted toml");
    let out = Command::new(&portable_exe)
        .args(["channel", "set", "stable"])
        .env("HERDR_LANGUAGE", "en")
        .env("HERDR_CONFIG_PATH", &cfg_path)
        .output()
        .expect("run channel set stable on quoted table");
    // Config write succeeds; subsequent self_update stops cleanly due to portable guard (no network).
    assert!(
        stdout(&out).contains("Herdr update channel set to stable"),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&out),
        stderr(&out)
    );
    let quoted_written = std::fs::read_to_string(&cfg_path).expect("read updated quoted config");
    let quoted_parsed: toml::Table = toml::from_str(&quoted_written).expect("valid quoted TOML");
    assert_eq!(quoted_parsed["update"]["channel"].as_str(), Some("stable"));

    let multi_path = dir.root.join("multiline-config.toml");
    let multi_src = "note = \"\"\"\n[update]\nchannel = \"inside\"\n\"\"\"\n";
    std::fs::write(&multi_path, multi_src).expect("write multiline toml");
    let out2 = Command::new(&portable_exe)
        .args(["channel", "set", "stable"])
        .env("HERDR_LANGUAGE", "en")
        .env("HERDR_CONFIG_PATH", &multi_path)
        .output()
        .expect("run channel set stable on multiline string");
    assert!(
        stdout(&out2).contains("Herdr update channel set to stable"),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&out2),
        stderr(&out2)
    );
    let multi_written = std::fs::read_to_string(&multi_path).expect("read updated multiline");
    let multi_parsed: toml::Table = toml::from_str(&multi_written).expect("valid multiline TOML");
    assert_eq!(
        multi_parsed["note"].as_str(),
        Some("[update]\nchannel = \"inside\"\n")
    );
    assert_eq!(multi_parsed["update"]["channel"].as_str(), Some("stable"));

    // Dotted sibling key without [update] table header.
    let dotted_path = dir.root.join("dotted-config.toml");
    std::fs::write(&dotted_path, "update.version_check = false\n").expect("write dotted toml");
    let out3 = Command::new(&portable_exe)
        .args(["channel", "set", "stable"])
        .env("HERDR_LANGUAGE", "en")
        .env("HERDR_CONFIG_PATH", &dotted_path)
        .output()
        .expect("run channel set stable on dotted sibling");
    assert!(
        stdout(&out3).contains("Herdr update channel set to stable"),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&out3),
        stderr(&out3)
    );
    let dotted_parsed: toml::Table =
        toml::from_str(&std::fs::read_to_string(&dotted_path).expect("read dotted config"))
            .expect("valid dotted TOML");
    assert_eq!(
        dotted_parsed["update"]["version_check"].as_bool(),
        Some(false)
    );
    assert_eq!(dotted_parsed["update"]["channel"].as_str(), Some("stable"));

    // Inline table representation including triple-quoted strings with embedded quotes/commas.
    let inline_path = dir.root.join("inline-config.toml");
    let inline_src = concat!(
        "update = { channel = \"preview\", version_check = false, ",
        "note = \"\"\"CSV \"left,right\" example\"\"\" }\n",
    );
    let inline_before: toml::Table = toml::from_str(inline_src).expect("valid initial inline TOML");
    std::fs::write(&inline_path, inline_src).expect("write inline toml");
    let out4 = Command::new(&portable_exe)
        .args(["channel", "set", "stable"])
        .env("HERDR_LANGUAGE", "en")
        .env("HERDR_CONFIG_PATH", &inline_path)
        .output()
        .expect("run channel set stable on inline table");
    assert!(
        stdout(&out4).contains("Herdr update channel set to stable"),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&out4),
        stderr(&out4)
    );
    let inline_parsed: toml::Table =
        toml::from_str(&std::fs::read_to_string(&inline_path).expect("read inline config"))
            .expect("valid inline TOML");
    assert_eq!(inline_parsed["update"]["channel"].as_str(), Some("stable"));
    assert_eq!(
        inline_parsed["update"]["version_check"].as_bool(),
        Some(false)
    );
    assert_eq!(
        inline_parsed["update"]["note"].as_str(),
        inline_before["update"]["note"].as_str(),
        "unrelated triple-quoted string in inline table must remain identical"
    );

    // Inline table containing a multi-line array with element-end `#` comments.
    let array_comment_path = dir.root.join("inline-array-comment.toml");
    let array_comment_src = concat!(
        "update = { channel = \"preview\", tags = [\n",
        "  \"a\", # keep inner comment\n",
        "  \"b\"\n",
        "] } # trailing\n",
    );
    let array_comment_before: toml::Table =
        toml::from_str(array_comment_src).expect("valid initial inline array comment TOML");
    std::fs::write(&array_comment_path, array_comment_src).expect("write inline array comment");
    let out5 = Command::new(&portable_exe)
        .args(["channel", "set", "stable"])
        .env("HERDR_LANGUAGE", "en")
        .env("HERDR_CONFIG_PATH", &array_comment_path)
        .output()
        .expect("run channel set stable on inline table with array comment");
    assert!(
        stdout(&out5).contains("Herdr update channel set to stable"),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&out5),
        stderr(&out5)
    );
    let array_comment_parsed: toml::Table = toml::from_str(
        &std::fs::read_to_string(&array_comment_path).expect("read inline array comment config"),
    )
    .expect("valid inline array comment TOML");
    assert_eq!(
        array_comment_parsed["update"]["channel"].as_str(),
        Some("stable")
    );
    assert_eq!(
        array_comment_parsed["update"]["tags"],
        array_comment_before["update"]["tags"]
    );
}

#[cfg(windows)]
#[test]
fn windows_xdg_and_env_portable_modes_refuse_self_update_without_marker_file() {
    let dir = CliLanguageConfig::new();
    let portable_exe = dir.root.join("herdr.exe");
    let source_exe = std::path::Path::new(env!("CARGO_BIN_EXE_herdr"));
    if std::fs::hard_link(source_exe, &portable_exe).is_err() {
        std::fs::copy(source_exe, &portable_exe).expect("copy herdr binary");
    }
    // Deliberately do NOT create `herdr.portable`: test README's XDG script & HERDR_PORTABLE=1.
    let xdg_cfg = dir.root.join("data").join("config");
    let xdg_state = dir.root.join("data").join("state");
    let xdg_out = Command::new(&portable_exe)
        .arg("update")
        .env("HERDR_LANGUAGE", "en")
        .env("XDG_CONFIG_HOME", &xdg_cfg)
        .env("XDG_STATE_HOME", &xdg_state)
        .env_remove("HERDR_PORTABLE")
        .env_remove("HERDR_CONFIG_PATH")
        .env_remove("HERDR_SESSION")
        .output()
        .expect("run XDG portable herdr update");
    assert_eq!(xdg_out.status.code(), Some(1), "{}", stderr(&xdg_out));
    assert!(
        stderr(&xdg_out).contains("self-update is disabled for Windows portable installs"),
        "unexpected stderr:\n{}",
        stderr(&xdg_out)
    );

    let env_out = Command::new(&portable_exe)
        .arg("update")
        .env("HERDR_LANGUAGE", "zh")
        .env("HERDR_PORTABLE", "1")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("XDG_STATE_HOME")
        .env_remove("HERDR_CONFIG_PATH")
        .env_remove("HERDR_SESSION")
        .output()
        .expect("run HERDR_PORTABLE=1 herdr update");
    assert_eq!(env_out.status.code(), Some(1), "{}", stderr(&env_out));
    assert!(
        stderr(&env_out).contains("Windows 便携版已禁用自动更新"),
        "unexpected stderr:\n{}",
        stderr(&env_out)
    );
}

#[test]
fn config_reset_keys_preserves_damaged_config_byte_for_byte() {
    let dir = CliLanguageConfig::new();
    let path = dir.root.join("damaged.toml");
    for original in [
        b"\xEF\xBB\xBF[keys]\nprefix = \n".as_slice(),
        b"[keys]\nprefix = \"ctrl+a\"\n\xff",
    ] {
        fs::write(&path, original).unwrap();
        let result = Command::new(env!("CARGO_BIN_EXE_herdr"))
            .args(["config", "reset-keys"])
            .current_dir(&dir.root)
            .env("HERDR_CONFIG_PATH", &path)
            .env("XDG_CONFIG_HOME", &dir.root)
            .env("XDG_STATE_HOME", &dir.root)
            .env_remove("HERDR_SESSION")
            .output()
            .expect("run reset-keys on damaged config");
        assert!(!result.status.success());
        assert_eq!(fs::read(&path).unwrap(), original);
    }
}

#[test]
fn config_reset_keys_does_not_replace_existing_backups() {
    let dir = CliLanguageConfig::new();
    let path = dir.root.join("custom.toml");
    let original = b"\xef\xbb\xbf[keys]\r\nprefix = \"ctrl+b\"\r\n[ui]\r\nmode = \"tui\"\r\n";
    fs::write(&path, original).unwrap();
    let start = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let prior = (start..start + 30)
        .map(|time| dir.root.join(format!("custom.toml.bak-keybind-v2-{time}")))
        .collect::<Vec<_>>();
    for old in &prior {
        fs::write(old, b"private prior backup").unwrap();
    }
    let result = Command::new(env!("CARGO_BIN_EXE_herdr"))
        .args(["config", "reset-keys"])
        .current_dir(&dir.root)
        .env("HERDR_CONFIG_PATH", &path)
        .env("XDG_CONFIG_HOME", &dir.root)
        .env("XDG_STATE_HOME", &dir.root)
        .env_remove("HERDR_SESSION")
        .output()
        .unwrap();
    assert!(result.status.success(), "{}", stderr(&result));
    for old in &prior {
        assert_eq!(fs::read(old).unwrap(), b"private prior backup");
    }
    let backups = fs::read_dir(&dir.root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|p| p.is_file() && *p != path && !prior.contains(p))
        .collect::<Vec<_>>();
    assert_eq!(backups.len(), 1);
    assert_eq!(fs::read(&backups[0]).unwrap(), original);
    assert!(stdout(&result).contains(&backups[0].display().to_string()));
    assert!(!fs::read_to_string(path).unwrap().contains("[keys]"));
}

#[test]
fn config_reset_keys_handles_utf8_bom_and_removes_first_keys_table() {
    let dir = CliLanguageConfig::new();
    let cfg_path = dir.root.join("bom-keys.toml");
    std::fs::write(
        &cfg_path,
        b"\xEF\xBB\xBF[keys]\nprefix = \"ctrl+a\"\n\n[keys.indexed]\n1 = \"select_window_1\"\n\n[ui]\nmode = \"tui\"\n",
    )
    .expect("write BOM config");

    let out = Command::new(env!("CARGO_BIN_EXE_herdr"))
        .args(["config", "reset-keys"])
        .env("HERDR_LANGUAGE", "en")
        .env("HERDR_CONFIG_PATH", &cfg_path)
        .env_remove("HERDR_SESSION")
        .output()
        .expect("run herdr config reset-keys");
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));

    let written = std::fs::read_to_string(&cfg_path).expect("read reset config");
    assert!(!written.contains('\u{feff}'), "unexpected BOM: {written:?}");
    let parsed: toml::Table = toml::from_str(&written).expect("valid TOML after reset-keys");
    assert!(
        !parsed.contains_key("keys"),
        "keys section must be gone after reset-keys:\n{written}"
    );
    assert_eq!(parsed["ui"]["mode"].as_str(), Some("tui"));
}

#[test]
fn workspace_projection_keeps_localized_help_and_stable_subcommands() {
    let config = CliLanguageConfig::new();
    for (lang, title, list) in [
        ("zh", "通过套接字 API 管理工作区", "列出工作区"),
        (
            "en",
            "Manage workspaces over the socket API",
            "List workspaces",
        ),
    ] {
        let result = config.run(lang, &["workspace", "--help"]);
        assert!(result.status.success(), "{}", stderr(&result));
        let help = stdout(&result);
        assert!(
            help.contains(title) && help.contains("list") && help.contains(list),
            "{help}"
        );
    }
}

#[test]
fn projected_agent_options_use_localized_footer() {
    let result = CliLanguageConfig::new().run("zh", &["agent", "wait", "--help"]);
    assert!(result.status.success(), "{}", stderr(&result));
    let help = stdout(&result);
    assert!(
        help.contains("不带 --until 时，匹配 idle、done 或 blocked。")
            && help.contains("不带 --timeout 时会无限期等待。")
            && help.contains("要匹配的状态；重复指定可匹配多个状态"),
        "{help}"
    );
}
