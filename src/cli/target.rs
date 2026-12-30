use std::cell::RefCell;
use std::io;

use crate::api::client::{ApiClient, ConnectionTarget};
use crate::client::endpoint::{EndpointCatalog, SavedSshEndpoint};

thread_local! {
    // CLI dispatch is synchronous. Scope routing to this command, never the runtime or TUI.
    static TARGET: RefCell<Option<MachineTarget>> = const { RefCell::new(None) };
}

struct MachineTarget {
    profile: SavedSshEndpoint,
    bridge: Option<crate::remote::SavedSshApiBridge>,
    #[cfg(test)]
    client_override: Option<ApiClient>,
}

struct TargetScope(Option<MachineTarget>);

impl Drop for TargetScope {
    fn drop(&mut self) {
        TARGET.with(|target| *target.borrow_mut() = self.0.take());
    }
}

pub(super) fn maybe_run(args: &[String]) -> Option<io::Result<super::CommandOutcome>> {
    let (selector, args) = match parse_machine_prefix(args) {
        Ok(Some(target)) => target,
        Ok(None) => return None,
        Err(error) => return Some(usage_error(error)),
    };
    Some((|| {
        if let Err(error) = validate_machine_command(&args) {
            return usage_error(error);
        }
        if super::spec::print_requested_help(&args)? {
            return Ok(super::CommandOutcome::Handled(0));
        }
        let profiles = EndpointCatalog::load_profiles().map_err(io::Error::other)?;
        let profile = match resolve_machine(&profiles, &selector) {
            Ok(profile) => profile.clone(),
            Err(error) => return usage_error(error),
        };
        let _scope = TARGET.with(|target| {
            TargetScope(target.replace(Some(MachineTarget {
                profile,
                bridge: None,
                #[cfg(test)]
                client_override: None,
            })))
        });
        super::maybe_run(&args)
    })())
}

/// The line that reports an error of a command that names a machine. The error
/// text stands for what the command reports.
pub(super) fn machine_error_line(error: impl std::fmt::Display) -> String {
    format!("{}{error}", crate::i18n::tr("error: "))
}

fn usage_error(error: String) -> io::Result<super::CommandOutcome> {
    eprintln!("{}", machine_error_line(&error));
    Ok(super::CommandOutcome::Handled(2))
}

pub(super) fn is_remote() -> bool {
    TARGET.with(|target| target.borrow().is_some())
}

pub(super) fn api_client() -> io::Result<ApiClient> {
    TARGET.with(|target| {
        let mut target = target.borrow_mut();
        let Some(target) = target.as_mut() else {
            return Ok(ApiClient::local());
        };
        #[cfg(test)]
        if let Some(client) = &target.client_override {
            return Ok(client.clone());
        }
        if target.bridge.is_none() {
            target.bridge = Some(
                crate::remote::SavedSshApiBridge::start(
                    target.profile.id.as_str(),
                    &target.profile.target,
                    &target.profile.session,
                    true,
                    true,
                )
                .map_err(|error| machine_start_error(&target.profile.label, &error))?,
            );
        }
        let bridge = target
            .bridge
            .as_ref()
            .ok_or_else(|| io::Error::other(crate::i18n::tr("machine bridge unavailable")))?;
        Ok(ApiClient::for_target(ConnectionTarget::SocketPath(
            bridge.socket_path().to_owned(),
        )))
    })
}

pub(super) fn server_status(
    client: &ApiClient,
) -> Result<crate::api::RuntimeStatus, crate::api::client::ApiClientError> {
    let probe = || {
        if is_remote() {
            client.status_with_timeout(std::time::Duration::from_secs(15))
        } else {
            client.status()
        }
    };
    let error = match probe() {
        Ok(status) => return Ok(status),
        Err(error) => error,
    };
    // Only this read-only probe may rediscover and retry. Requests that follow
    // the probe must never be replayed after an ambiguous SSH failure.
    TARGET.with(|target| {
        let mut target = target.borrow_mut();
        let Some(target) = target.as_mut() else {
            return Err(error);
        };
        let Some(bridge) = target.bridge.as_ref() else {
            return Err(error);
        };
        let failure = bridge.reported_failure();
        let stale_metadata = bridge.used_cached_metadata
            && failure
                .as_ref()
                .is_some_and(crate::remote::SavedSshApiBridge::stale_metadata_failure);
        if !bridge.can_retry || (!stale_metadata && !bridge.recover_transport()) {
            return Err(failure.map(Into::into).unwrap_or(error));
        }
        if stale_metadata {
            bridge.invalidate_metadata();
        }
        target.bridge.take();
        target.bridge = Some(crate::remote::SavedSshApiBridge::start(
            target.profile.id.as_str(),
            &target.profile.target,
            &target.profile.session,
            !stale_metadata,
            false,
        )?);
        Ok(())
    })?;
    probe()
}

pub(super) fn remote_error(error: io::Error) -> io::Error {
    TARGET.with(|target| {
        let target = target.borrow();
        let Some(target) = target.as_ref() else {
            return error;
        };
        let error = target
            .bridge
            .as_ref()
            .and_then(|bridge| bridge.reported_failure())
            .unwrap_or(error);
        machine_request_error(&target.profile.label, &target.profile.session, &error)
    })
}

pub(super) fn restart_guidance() -> String {
    TARGET.with(|target| match target.borrow().as_ref() {
        Some(target) => remote_restart_guidance(&target.profile.label, &target.profile.session),
        None => crate::session::active_restart_after_update_guidance(),
    })
}

/// The error of a failed start of the bridge to the machine that runs the
/// server. The error text stands for what the bridge reports.
fn machine_start_error(label: &str, error: &io::Error) -> io::Error {
    io::Error::new(
        error.kind(),
        format!("{}{error}", crate::i18n::trf("machine '{0}': ", &[label])),
    )
}

/// The error of a failed request to the server on the machine, naming the
/// machine and the session.
fn machine_request_error(label: &str, session: &str, error: &io::Error) -> io::Error {
    io::Error::new(
        error.kind(),
        format!(
            "{}{error}",
            crate::i18n::trf("machine '{0}' (session {1}): ", &[label, session])
        ),
    )
}

/// The restart guidance for the server on a remote machine. In Chinese the
/// guidance is a sentence of its own, like the local restart guidance.
fn remote_restart_guidance(label: &str, session: &str) -> String {
    crate::i18n::trf("Update Herdr and restart the server on machine '{0}' (session {1}). Stopping the server exits its pane processes.", &[label, session])
}

pub(super) fn remote_identity() -> Option<(String, String)> {
    TARGET.with(|target| {
        target.borrow().as_ref().map(|target| {
            (
                target.profile.id.to_string(),
                target.profile.session.clone(),
            )
        })
    })
}

pub(super) fn socket_label() -> String {
    match remote_identity() {
        Some((id, session)) => format!("machine:{id}/{session}"),
        None => crate::api::socket_path().display().to_string(),
    }
}

pub(super) fn remote_path_is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.starts_with('/')
        || path.starts_with("\\\\")
        || (bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && matches!(bytes[2], b'/' | b'\\'))
}

pub(super) fn caller_pane_id() -> Option<String> {
    if is_remote() {
        return None;
    }
    std::env::var("HERDR_PANE_ID")
        .ok()
        .filter(|value| !value.trim().is_empty())
}

fn parse_machine_prefix(args: &[String]) -> Result<Option<(String, Vec<String>)>, String> {
    let mut index = 1;
    let mut machine = None;
    let mut other_prefix = false;
    while let Some(arg) = args.get(index) {
        if arg == "--machine" || arg.starts_with("--machine=") {
            if machine.is_some() {
                return Err(crate::i18n::trf(
                    "{0} can only be specified once",
                    &["--machine"],
                ));
            }
            let value = if let Some(value) = arg.strip_prefix("--machine=") {
                value.to_owned()
            } else {
                index += 1;
                args.get(index)
                    .cloned()
                    .ok_or(crate::i18n::trf("missing value for {0}", &["--machine"]))?
            };
            if value.trim().is_empty() || value.starts_with('-') {
                return Err(crate::i18n::tr(
                    "--machine requires a saved machine label or profile ID",
                )
                .into());
            }
            machine = Some(value);
        } else if arg.starts_with('-') && arg != "--" {
            other_prefix = true;
            if matches!(
                arg.as_str(),
                "--session" | "--remote" | "--remote-keybindings"
            ) {
                index += 1;
            }
        } else {
            break;
        }
        index += 1;
    }
    let Some(machine) = machine else {
        return Ok(None);
    };
    if other_prefix {
        return Err(crate::i18n::tr("--machine cannot be combined with other launch options; it uses the saved machine's session").into());
    }
    if index >= args.len() || args[index] == "--" {
        return Err(crate::i18n::usage(
            "usage: herdr --machine <label-or-id> <command>",
        ));
    }
    let mut cleaned = vec![args[0].clone()];
    cleaned.extend_from_slice(&args[index..]);
    Ok(Some((machine, cleaned)))
}

pub(super) fn resolve_machine<'a>(
    profiles: &'a [SavedSshEndpoint],
    selector: &str,
) -> Result<&'a SavedSshEndpoint, String> {
    let profile = if let Some(profile) = profiles
        .iter()
        .find(|profile| profile.id.as_str() == selector)
    {
        profile
    } else {
        let mut matches = profiles.iter().filter(|profile| profile.label == selector);
        let profile = matches.next().ok_or_else(|| {
            crate::i18n::trf(
                "unknown machine '{0}'; use `herdr machine list`",
                &[selector],
            )
        })?;
        if matches.next().is_some() {
            return Err(crate::i18n::trf(
                "machine label '{0}' is ambiguous; use its profile ID",
                &[selector],
            ));
        }
        profile
    };
    if !profile.enabled {
        return Err(crate::i18n::trf("machine '{0}' is disabled", &[selector]));
    }
    Ok(profile)
}

fn validate_machine_command(args: &[String]) -> Result<(), String> {
    let command = args.get(1).map(String::as_str).unwrap_or_default();
    let subcommand = args.get(2).map(String::as_str).unwrap_or_default();
    let supported = match command {
        "workspace" | "worktree" | "tab" | "pane" | "notification" => true,
        "agent" => {
            subcommand != "attach"
                && !(subcommand == "explain"
                    && args[3..]
                        .iter()
                        .any(|arg| arg == "--file" || arg.starts_with("--file=")))
        }
        "api" => subcommand == "snapshot",
        "status" => subcommand == "server",
        "plugin" => matches!(
            subcommand,
            "link" | "unlink" | "enable" | "disable" | "list" | "action" | "log" | "logs" | "pane"
        ),
        "server" => matches!(
            subcommand,
            "stop" | "reload-config" | "agent-manifests" | "reload-agent-manifests"
        ),
        _ => false,
    };
    if supported {
        Ok(())
    } else {
        Err(crate::i18n::trf("`{0} {1}` is not an API-backed machine command; --machine does not run local management commands or attach a TUI", &[command, subcommand]))
    }
}

#[cfg(test)]
pub(super) fn with_test_client<T>(client: ApiClient, run: impl FnOnce() -> T) -> T {
    let _scope = TARGET.with(|target| {
        TargetScope(
            target.replace(Some(MachineTarget {
                profile: SavedSshEndpoint::new("test-machine", "unused", "remote-session")
                    .expect("valid test profile"),
                bridge: None,
                client_override: Some(client),
            })),
        )
    });
    run()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).into()).collect()
    }

    #[test]
    fn machine_prefix_routes_without_consuming_command_payload() {
        for prefix in [args(&["--machine", "mac"]), args(&["--machine=mac"])] {
            let mut input = args(&["herdr"]);
            input.extend(prefix);
            input.extend(args(&["agent", "prompt", "w4:p1", "--machine"]));
            assert_eq!(
                parse_machine_prefix(&input).unwrap(),
                Some((
                    "mac".into(),
                    args(&["herdr", "agent", "prompt", "w4:p1", "--machine"])
                ))
            );
        }
        assert_eq!(
            parse_machine_prefix(&args(&[
                "herdr",
                "agent",
                "prompt",
                "w4:p1",
                "--machine=mac"
            ]))
            .unwrap(),
            None
        );
    }

    #[test]
    fn machine_prefix_rejects_missing_target_and_conflicting_global_options() {
        for input in [
            args(&["herdr", "--machine"]),
            args(&["herdr", "--machine="]),
            args(&["herdr", "--machine", "--help"]),
            args(&["herdr", "--machine", "mac"]),
            args(&[
                "herdr",
                "--machine",
                "mac",
                "--machine",
                "other",
                "agent",
                "list",
            ]),
            args(&[
                "herdr",
                "--machine",
                "mac",
                "--session",
                "other",
                "agent",
                "list",
            ]),
            args(&[
                "herdr",
                "--session",
                "other",
                "--machine",
                "mac",
                "agent",
                "list",
            ]),
            args(&[
                "herdr",
                "--remote",
                "other",
                "--machine",
                "mac",
                "agent",
                "list",
            ]),
        ] {
            assert!(parse_machine_prefix(&input).is_err(), "{input:?}");
        }
    }

    #[test]
    fn machine_resolution_requires_a_unique_enabled_saved_machine() {
        let mac = SavedSshEndpoint::new("mac", "mac-ssh", "agents").unwrap();
        let other = SavedSshEndpoint::new("build", "builder", "default").unwrap();
        let profiles = vec![mac.clone(), other];
        assert_eq!(resolve_machine(&profiles, "mac").unwrap(), &mac);
        assert_eq!(resolve_machine(&profiles, mac.id.as_str()).unwrap(), &mac);
        let shadow = SavedSshEndpoint::new(mac.id.as_str(), "shadow", "default").unwrap();
        assert_eq!(
            resolve_machine(&[mac.clone(), shadow], mac.id.as_str()).unwrap(),
            &mac
        );
        assert!(resolve_machine(&profiles, "mac-ssh").is_err());
        assert!(resolve_machine(&profiles, "missing").is_err());
        let duplicate = SavedSshEndpoint::new("mac", "other", "default").unwrap();
        assert!(resolve_machine(&[mac.clone(), duplicate], "mac").is_err());
        let mut disabled = mac;
        disabled.enabled = false;
        assert!(resolve_machine(&[disabled], "mac").is_err());
    }

    #[test]
    fn machine_commands_reject_local_side_effects_and_tui_attach() {
        for command in [
            &["update"][..],
            &["config", "reset-keys"],
            &["machine", "remove", "mac"],
            &["session", "delete", "default"],
            &["server", "live-handoff"],
            &["agent", "attach", "w4:p1"],
            &["terminal", "attach", "w4:p1"],
            &["terminal", "session", "control", "w4:p1"],
            &["plugin", "install", "./plugin"],
            &["integration", "install", "pi"],
            &["api", "schema", "--output", "schema.json"],
            &["status", "client"],
        ] {
            let mut input = args(&["herdr"]);
            input.extend(args(command));
            assert!(validate_machine_command(&input).is_err(), "{input:?}");
        }
        for command in [
            &["agent", "list"][..],
            &["agent", "wait", "w4:p1"],
            &["pane", "split", "w4:p1", "--direction", "right"],
            &["workspace", "list"],
            &["worktree", "create", "--branch", "feature"],
            &["tab", "list"],
            &["api", "snapshot"],
            &["server", "stop"],
        ] {
            let mut input = args(&["herdr"]);
            input.extend(args(command));
            assert!(validate_machine_command(&input).is_ok(), "{input:?}");
        }
    }

    const LABEL: &str = "lab";
    const SESSION: &str = "s1";

    /// Runs `run` with a machine as the current target. The machine has no
    /// bridge, so no process is started.
    fn with_test_machine(run: impl FnOnce()) {
        let _scope = TARGET.with(|target| {
            TargetScope(
                target.replace(Some(MachineTarget {
                    profile: SavedSshEndpoint::new(LABEL, "unused", SESSION)
                        .expect("a valid machine for the test"),
                    bridge: None,
                    client_override: None,
                })),
            )
        });
        run();
    }

    // The expected English text is the sentence of the upstream Herdr source:
    // `api_client` and `remote_error` in src/cli/target.rs. The error text
    // stands for what the bridge reports.
    #[test]
    fn machine_errors_keep_the_upstream_sentences() {
        let error = io::Error::other("boom");
        crate::i18n::testing::assert_two_part_message(
            || machine_start_error(LABEL, &error).to_string(),
            &["machine '{0}': "],
            &format!("machine '{}': {error}", LABEL),
        );
        crate::i18n::testing::assert_two_part_message(
            || machine_request_error(LABEL, SESSION, &error).to_string(),
            &["machine '{0}' (session {1}): "],
            &format!("machine '{}' (session {}): {error}", LABEL, SESSION),
        );
        assert_eq!(machine_start_error(LABEL, &error).kind(), error.kind());
        assert_eq!(
            machine_request_error(LABEL, SESSION, &error).kind(),
            error.kind()
        );
    }

    #[test]
    fn remote_error_names_the_machine_of_the_current_target() {
        assert_eq!(remote_error(io::Error::other("boom")).to_string(), "boom");
        with_test_machine(|| {
            let wrapped = remote_error(io::Error::other("boom"));
            let error = io::Error::other("boom");
            assert_eq!(wrapped.kind(), error.kind());
            assert_eq!(
                wrapped.to_string(),
                machine_request_error(LABEL, SESSION, &error).to_string()
            );
        });
    }

    // The expected English text is the sentence of the upstream Herdr source:
    // `restart_guidance` in src/cli/target.rs. In Chinese the guidance is a
    // sentence of its own, like the local restart guidance.
    #[test]
    fn remote_restart_guidance_keeps_the_upstream_sentence() {
        let _restore = crate::i18n::testing::RestoreLang::new(crate::i18n::Lang::En);
        assert_eq!(
            remote_restart_guidance(LABEL, SESSION),
            format!("Update Herdr and restart the server on machine '{}' (session {}). Stopping the server exits its pane processes.", LABEL, SESSION)
        );
    }

    #[test]
    fn restart_guidance_follows_the_current_target() {
        let _restore = crate::i18n::testing::RestoreLang::new(crate::i18n::Lang::En);
        assert_eq!(
            restart_guidance(),
            crate::session::active_restart_after_update_guidance()
        );
        with_test_machine(|| {
            assert_eq!(restart_guidance(), remote_restart_guidance(LABEL, SESSION));
        });
    }

    #[test]
    fn restart_guidance_is_written_in_chinese_for_a_machine() {
        let _restore = crate::i18n::testing::RestoreLang::new(crate::i18n::Lang::Zh);
        with_test_machine(|| {
            assert_eq!(
                restart_guidance(),
                "请更新 Herdr，并重启机器 'lab'（会话 s1）上的服务。停止服务会结束其中的窗格进程。"
            );
        });
    }

    // The expected English text is the sentence of the upstream Herdr source:
    // `usage_error` in src/cli/target.rs and the command functions in
    // src/cli/machine.rs that report an error. The error text stands for what
    // the command reports.
    #[test]
    fn machine_error_line_keeps_the_upstream_sentence() {
        let error = "boom";
        crate::i18n::testing::assert_two_part_message(
            || machine_error_line(error),
            &["error: "],
            &format!("error: {error}"),
        );
    }
}
