use std::io::IsTerminal as _;

use crossterm::event::{Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::style::{Attribute, SetAttribute};
use crossterm::{cursor, execute, terminal};
use serde::Serialize;

use crate::client::endpoint::{EndpointCatalog, ProfileId, MAX_LABEL_BYTES};

/// The help of `herdr machine`. The synopsis lines are command syntax and
/// stay as they are; the heading and the notes follow the interface language.
fn help_text() -> String {
    const SYNOPSIS: &str = "  herdr machine list [--json]
  herdr machine status [<label-or-id>] [--json]
  herdr machine reconnect <label-or-id>
  herdr machine add <ssh-target> [--label <label>] [--remote-session <name>]
  herdr machine rename <profile-id> --label <label>
  herdr machine remove <profile-id>
  herdr machine enable <profile-id>
  herdr machine disable <profile-id>";
    format!(
        "{0}\n{1}\n\n{2}\n{3}\n{4}\n{5}\n{6}\n{7}",
        crate::i18n::tr("Usage:"),
        SYNOPSIS,
        crate::i18n::tr(
            "Add prepares the remote Herdr installation and starts its server before saving."
        ),
        crate::i18n::tr(
            "Missing or incompatible installations require approval in an interactive terminal."
        ),
        crate::i18n::tr("Changes apply automatically to open local Herdr clients."),
        crate::i18n::tr("Removing or disabling a machine leaves its remote sessions running."),
        crate::i18n::tr(
            "Saved machines contain only a label, SSH target, explicit Herdr session, and enabled state."
        ),
        crate::i18n::tr("SSH credentials and key material remain owned by OpenSSH.")
    )
}

#[derive(Serialize)]
struct MachineListRow<'a> {
    id: &'a str,
    label: &'a str,
    target: &'a str,
    session: &'a str,
    enabled: bool,
    selected: bool,
}

pub(super) fn run_machine_command(args: &[String]) -> std::io::Result<i32> {
    match args.first().map(String::as_str) {
        Some("list") => list(&args[1..]),
        Some("status") => status(&args[1..]),
        Some("reconnect") => reconnect(&args[1..]),
        Some("add") => add(&args[1..]),
        Some("rename") => rename(&args[1..]),
        Some("remove") => remove(&args[1..]),
        Some("enable") => set_enabled(&args[1..], true),
        Some("disable") => set_enabled(&args[1..], false),
        Some("help" | "--help" | "-h") => {
            println!("{}", help_text());
            Ok(0)
        }
        _ => {
            eprintln!("{}", help_text());
            Ok(2)
        }
    }
}

fn list(args: &[String]) -> std::io::Result<i32> {
    let json = match args {
        [] => false,
        [flag] if flag == "--json" => true,
        _ => {
            eprintln!(
                "{}",
                crate::i18n::usage("usage: herdr machine list [--json]")
            );
            return Ok(2);
        }
    };
    let catalog = load_catalog()?;
    let rows = catalog
        .ssh
        .iter()
        .map(|profile| MachineListRow {
            id: profile.id.as_str(),
            label: &profile.label,
            target: &profile.target,
            session: &profile.session,
            enabled: profile.enabled,
            selected: catalog.selected_profile.as_ref() == Some(&profile.id),
        })
        .collect::<Vec<_>>();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&rows).map_err(std::io::Error::other)?
        );
        return Ok(0);
    }
    if rows.is_empty() {
        println!("{}", crate::i18n::tr("No saved SSH machines."));
        return Ok(0);
    }
    for row in rows {
        let state = if row.enabled { "enabled" } else { "disabled" };
        println!(
            "{}\t{}\t{}\t{}\t{}",
            row.id, row.label, row.target, row.session, state
        );
    }
    Ok(0)
}

#[derive(Serialize)]
struct MachineStatusRow<'a> {
    id: &'a str,
    label: &'a str,
    status: &'static str,
    error: Option<String>,
}

fn status(args: &[String]) -> std::io::Result<i32> {
    let mut json = false;
    let mut selector = None;
    for arg in args {
        if arg == "--json" && !json {
            json = true;
        } else if !arg.starts_with('-') && selector.is_none() {
            selector = Some(arg.as_str());
        } else {
            eprintln!(
                "{}",
                crate::i18n::usage("usage: herdr machine status [<label-or-id>] [--json]")
            );
            return Ok(2);
        }
    }
    let catalog = load_catalog()?;
    let profiles = match selector {
        Some(selector) => match super::target::resolve_machine(&catalog.ssh, selector) {
            Ok(profile) => vec![profile],
            Err(error) => {
                eprintln!("{error}");
                return Ok(2);
            }
        },
        None => catalog.ssh.iter().collect(),
    };
    let rows = profiles
        .into_iter()
        .map(|profile| {
            let (status, error) = if !profile.enabled {
                ("disabled", None)
            } else {
                match crate::remote::check_saved_ssh(&profile.target, &profile.session) {
                    Ok(()) => ("reachable", None),
                    Err(error) => {
                        let message = error.to_string();
                        let status = if crate::remote::ssh_error_requires_authentication(&message) {
                            "auth required"
                        } else {
                            "error"
                        };
                        (status, Some(message))
                    }
                }
            };
            MachineStatusRow {
                id: profile.id.as_str(),
                label: &profile.label,
                status,
                error,
            }
        })
        .collect::<Vec<_>>();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&rows).map_err(std::io::Error::other)?
        );
    } else {
        for row in &rows {
            println!("{}\t{}\t{}", row.id, row.label, row.status);
            if let Some(error) = &row.error {
                println!("  {}", error.escape_debug());
            }
        }
        if rows.is_empty() {
            println!("{}", crate::i18n::tr("No saved SSH machines."));
        }
    }
    Ok(i32::from(rows.iter().any(|row| row.error.is_some())))
}

fn reconnect(args: &[String]) -> std::io::Result<i32> {
    use std::io::IsTerminal;
    let [selector] = args else {
        eprintln!(
            "{}",
            crate::i18n::usage("usage: herdr machine reconnect <label-or-id>")
        );
        return Ok(2);
    };
    let catalog = load_catalog()?;
    let profile = match super::target::resolve_machine(&catalog.ssh, selector) {
        Ok(profile) => profile,
        Err(error) => {
            eprintln!("{error}");
            return Ok(2);
        }
    };
    if !std::io::stdin().is_terminal() {
        eprintln!("{}", crate::i18n::tr("reconnect requires an interactive terminal; use herdr machine status for noninteractive checks"));
        return Ok(2);
    }
    let mut authentication = crate::remote::ssh_authentication_command(&profile.target)?;
    if !authentication.command.status()?.success() {
        eprintln!(
            "{}",
            crate::i18n::tr("SSH authentication failed; the saved machine was not changed.")
        );
        return Ok(1);
    }
    crate::remote::check_saved_ssh(&profile.target, &profile.session)?;
    println!(
        "{}",
        crate::i18n::trf(
            "Machine {0} is reachable. Open Herdr clients retry within 30 seconds.",
            &[profile.id.as_str()]
        )
    );
    Ok(0)
}

#[derive(Debug, PartialEq, Eq)]
struct AddArgs {
    target: String,
    label: Option<String>,
    session: Option<String>,
}

fn parse_add_args(args: &[String]) -> Result<AddArgs, String> {
    let args = super::expand_equals_args(args, &["--label", "--remote-session"]);
    let mut target = None;
    let mut label = None;
    let mut session = None;
    let mut index = 0;
    while index < args.len() {
        let (name, value) = match args[index].as_str() {
            "--label" | "--remote-session" => {
                let Some(value) = args.get(index + 1) else {
                    return Err(crate::i18n::trf("missing value for {0}", &[&args[index]]));
                };
                index += 2;
                (args[index - 2].as_str(), value.clone())
            }
            positional if !positional.starts_with('-') && target.is_none() => {
                target = Some(positional.to_owned());
                index += 1;
                continue;
            }
            unknown => {
                return Err(crate::i18n::trf(
                    "unknown machine add option: {0}",
                    &[unknown],
                ));
            }
        };
        match name {
            "--label" if label.is_none() => label = Some(value),
            "--remote-session" if session.is_none() => session = Some(value),
            "--remote-session" => {
                return Err(crate::i18n::trf(
                    "{0} can only be specified once",
                    &["--remote-session"],
                ));
            }
            "--label" => {
                return Err(crate::i18n::trf(
                    "{0} can only be specified once",
                    &["--label"],
                ));
            }
            _ => unreachable!("validated machine add option"),
        }
    }
    let target = target.ok_or_else(|| {
        "usage: herdr machine add <ssh-target> [--label <label>] [--remote-session <name>]"
            .to_owned()
    })?;
    Ok(AddArgs {
        target,
        label,
        session,
    })
}

/// Names the machine after the SSH host, plus the session when it is not the default.
fn default_label(target: &str, session: &str) -> String {
    let url = target
        .strip_prefix("ssh://")
        .map(|authority| authority.trim_end_matches('/'));
    let authority = url.unwrap_or(target);
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = match (url, host.strip_prefix('[')) {
        (Some(_), Some(bracketed)) => bracketed.split_once(']').map_or(host, |(ip, _)| ip),
        (Some(_), None) => host.split_once(':').map_or(host, |(host, _)| host),
        (None, _) => host,
    };
    if session == crate::session::DEFAULT_SESSION_NAME {
        host.to_owned()
    } else {
        format!("{host}/{session}")
    }
}

fn check_default_label(catalog: &EndpointCatalog, label: &str) -> Result<(), String> {
    if label.len() > MAX_LABEL_BYTES {
        return Err(crate::i18n::trf(
            "default machine name '{0}' is longer than {1} bytes; pass --label to choose a name",
            &[label, &MAX_LABEL_BYTES.to_string()],
        ));
    }
    if catalog.ssh.iter().any(|profile| profile.label == label) {
        return Err(crate::i18n::trf(
            "a machine named '{0}' already exists; pass --label to choose another name",
            &[label],
        ));
    }
    Ok(())
}

fn add(args: &[String]) -> std::io::Result<i32> {
    let AddArgs {
        target,
        label,
        session,
    } = match parse_add_args(args) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("{}", crate::i18n::usage(&error));
            return Ok(2);
        }
    };
    let mut setup = None;
    let session =
        if session.is_none() && std::io::stdin().is_terminal() && std::io::stderr().is_terminal() {
            let discovered = (|| {
                let connection = crate::remote::SavedSshSetup::connect(&target)?;
                let sessions = connection.running_sessions()?;
                let session = select_remote_session(&sessions, &target)?;
                setup = Some(connection);
                Ok::<_, std::io::Error>(session)
            })();
            match discovered {
                Ok(session) => session,
                Err(error) => {
                    eprintln!("{}", machine_not_saved_line(&error));
                    crate::remote::print_saved_ssh_error_hint(&error, &target);
                    return Ok(1);
                }
            }
        } else {
            session.unwrap_or_else(|| crate::session::DEFAULT_SESSION_NAME.to_owned())
        };
    let label_is_default = label.is_none();
    let label = label.unwrap_or_else(|| default_label(&target, &session));
    let mut catalog = load_catalog()?;
    if label_is_default {
        if let Err(error) = check_default_label(&catalog, &label) {
            eprintln!("{}", super::target::machine_error_line(&error));
            return Ok(2);
        }
    }
    match catalog.add_ssh(label.clone(), &target, session.clone()) {
        Ok(_) => {}
        Err(error) => {
            eprintln!("{}", super::target::machine_error_line(&error));
            return Ok(2);
        }
    }
    let metadata = match setup
        .map(Ok)
        .unwrap_or_else(|| crate::remote::SavedSshSetup::connect(&target))
        .and_then(|setup| setup.prepare(&session))
    {
        Ok(metadata) => metadata,
        Err(error) => {
            eprintln!("{}", machine_not_saved_line(&error));
            crate::remote::print_saved_ssh_error_hint(&error, &target);
            return Ok(1);
        }
    };
    // Setup can wait for human approval. Do not overwrite catalog edits made meanwhile.
    let mut catalog = load_catalog().map_err(remote_prepared_error)?;
    if label_is_default {
        if let Err(error) = check_default_label(&catalog, &label) {
            eprintln!("{}", machine_not_saved_line(&error));
            return Ok(2);
        }
    }
    let id = match catalog.add_ssh(label, &target, &session) {
        Ok(id) => id,
        Err(error) => {
            eprintln!("{}", super::target::machine_error_line(&error));
            return Ok(2);
        }
    };
    store_catalog(&catalog).map_err(remote_prepared_error)?;
    if let Some(metadata) = metadata {
        crate::client::endpoint::SshMetadataCache::new(id.as_str(), &target, &session)?
            .store(&metadata);
    }
    println!(
        "{}",
        crate::i18n::trf(
            "Saved SSH machine {0}. Remote server is ready.",
            &[id.as_str()]
        )
    );
    println!(
        "{}",
        crate::i18n::tr("Open Herdr clients connect automatically.")
    );
    Ok(0)
}

fn select_remote_session(sessions: &[String], target: &str) -> std::io::Result<String> {
    match sessions {
        [] => return Ok(crate::session::DEFAULT_SESSION_NAME.to_owned()),
        [session] => return Ok(session.clone()),
        _ => {}
    }

    let _raw_mode = RawModeGuard::enable()?;
    let mut output = std::io::stderr();
    let mut selected = 0;
    render_remote_session_picker(&mut output, target, sessions, selected, false)?;
    loop {
        let Event::Key(key) = crossterm::event::read()? else {
            continue;
        };
        if !matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) {
            continue;
        }
        match key.code {
            KeyCode::Up => selected = selected.checked_sub(1).unwrap_or(sessions.len() - 1),
            KeyCode::Down => selected = (selected + 1) % sessions.len(),
            KeyCode::Enter => return Ok(sessions[selected].clone()),
            KeyCode::Esc => break,
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => break,
            _ => continue,
        }
        render_remote_session_picker(&mut output, target, sessions, selected, true)?;
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::Interrupted,
        crate::i18n::tr("remote session selection cancelled"),
    ))
}

struct RawModeGuard;

impl RawModeGuard {
    fn enable() -> std::io::Result<Self> {
        terminal::enable_raw_mode()?;
        Ok(Self)
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}

fn render_remote_session_picker(
    output: &mut impl std::io::Write,
    target: &str,
    sessions: &[String],
    selected: usize,
    redraw: bool,
) -> std::io::Result<()> {
    if redraw {
        execute!(output, cursor::MoveUp((sessions.len() + 2) as u16))?;
    }
    execute!(output, terminal::Clear(terminal::ClearType::CurrentLine))?;
    write!(
        output,
        "{}\r\n",
        crate::i18n::trf("Running sessions on {0}:", &[target])
    )?;
    for (index, session) in sessions.iter().enumerate() {
        execute!(output, terminal::Clear(terminal::ClearType::CurrentLine))?;
        if index == selected {
            execute!(output, SetAttribute(Attribute::Bold))?;
            write!(output, "> {session}")?;
            execute!(output, SetAttribute(Attribute::Reset))?;
            write!(output, "\r\n")?;
        } else {
            write!(output, "  {session}\r\n")?;
        }
    }
    execute!(output, terminal::Clear(terminal::ClearType::CurrentLine))?;
    write!(
        output,
        "{}\r\n",
        crate::i18n::tr("↑/↓ select · Enter confirm · Esc cancel")
    )?;
    output.flush()
}

fn rename(args: &[String]) -> std::io::Result<i32> {
    let args = super::expand_equals_args(args, &["--label"]);
    let [raw_id, flag, label] = args.as_slice() else {
        eprintln!(
            "{}",
            crate::i18n::usage("usage: herdr machine rename <profile-id> --label <label>")
        );
        return Ok(2);
    };
    if flag != "--label" {
        eprintln!(
            "{}",
            crate::i18n::usage("usage: herdr machine rename <profile-id> --label <label>")
        );
        return Ok(2);
    }
    let id = match ProfileId::parse(raw_id.clone()) {
        Ok(id) => id,
        Err(error) => {
            eprintln!("{}", super::target::machine_error_line(&error));
            return Ok(2);
        }
    };
    let mut catalog = load_catalog()?;
    match catalog.rename_ssh(&id, label) {
        Ok(true) => {}
        Ok(false) => {
            eprintln!(
                "{}",
                crate::i18n::trf("machine profile {0} was not found", &[&id.to_string()])
            );
            return Ok(1);
        }
        Err(error) => {
            eprintln!("{}", super::target::machine_error_line(&error));
            return Ok(2);
        }
    }
    store_catalog(&catalog)?;
    println!(
        "{}",
        crate::i18n::trf("Renamed SSH machine {0}.", &[id.as_str()])
    );
    Ok(0)
}

fn remove(args: &[String]) -> std::io::Result<i32> {
    let Some(id) = one_profile_id(args, "usage: herdr machine remove <profile-id>")? else {
        return Ok(2);
    };
    let mut catalog = load_catalog()?;
    let previous_selection = catalog.selected_profile.clone();
    let metadata_cache = catalog
        .ssh
        .iter()
        .find(|profile| profile.id == id)
        .map(|profile| {
            crate::client::endpoint::SshMetadataCache::new(
                id.as_str(),
                &profile.target,
                &profile.session,
            )
        })
        .transpose()?;
    if !catalog.remove_ssh(&id) {
        eprintln!(
            "{}",
            crate::i18n::trf("machine profile {0} was not found", &[&id.to_string()])
        );
        return Ok(1);
    }
    store_catalog(&catalog)?;
    if let Some(cache) = metadata_cache {
        cache.invalidate();
    }
    if catalog.selected_profile != previous_selection {
        catalog.store_selection().map_err(std::io::Error::other)?;
    }
    println!(
        "{}",
        crate::i18n::trf("Removed SSH machine {0}.", &[id.as_str()])
    );
    Ok(0)
}

fn set_enabled(args: &[String], enabled: bool) -> std::io::Result<i32> {
    let action = if enabled { "enable" } else { "disable" };
    let usage = format!("usage: herdr machine {action} <profile-id>");
    let Some(id) = one_profile_id(args, &usage)? else {
        return Ok(2);
    };
    let mut catalog = load_catalog()?;
    let previous_selection = catalog.selected_profile.clone();
    if !catalog.set_enabled(&id, enabled) {
        eprintln!(
            "{}",
            crate::i18n::trf("machine profile {0} was not found", &[&id.to_string()])
        );
        return Ok(1);
    }
    store_catalog(&catalog)?;
    if catalog.selected_profile != previous_selection {
        catalog.store_selection().map_err(std::io::Error::other)?;
    }
    println!(
        "{}",
        if enabled {
            crate::i18n::trf("Enabled SSH machine {0}.", &[id.as_str()])
        } else {
            crate::i18n::trf("Disabled SSH machine {0}.", &[id.as_str()])
        }
    );
    Ok(0)
}

fn one_profile_id(args: &[String], usage: &str) -> std::io::Result<Option<ProfileId>> {
    let [raw] = args else {
        eprintln!("{}", crate::i18n::usage(usage));
        return Ok(None);
    };
    match ProfileId::parse(raw.clone()) {
        Ok(id) => Ok(Some(id)),
        Err(error) => {
            eprintln!("{}", super::target::machine_error_line(&error));
            Ok(None)
        }
    }
}

fn load_catalog() -> std::io::Result<EndpointCatalog> {
    EndpointCatalog::load().map_err(std::io::Error::other)
}

fn store_catalog(catalog: &EndpointCatalog) -> std::io::Result<()> {
    catalog.store_profiles().map_err(std::io::Error::other)
}

/// The line that reports a failed step while a remote machine is added,
/// with the note that the machine was not saved.
fn machine_not_saved_line(error: impl std::fmt::Display) -> String {
    format!(
        "{}{error}{}",
        crate::i18n::tr("error: "),
        crate::i18n::tr("; machine was not saved")
    )
}

/// The error of a failed step after the remote machine was prepared, with
/// the note that the machine was not saved.
fn remote_prepared_error(error: std::io::Error) -> std::io::Error {
    std::io::Error::other(format!(
        "{}{error}",
        crate::i18n::tr("remote prepared, but machine was not saved: ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_parser_preserves_values_across_argument_orders() {
        for (args, session) in [
            (vec!["--label", "coder", "workstation.coder"], None),
            (vec!["workstation.coder", "--label", "coder"], None),
            (
                vec![
                    "--remote-session",
                    "agents",
                    "workstation.coder",
                    "--label",
                    "coder",
                ],
                Some("agents"),
            ),
            (
                vec![
                    "--label=coder",
                    "--remote-session=agents",
                    "workstation.coder",
                ],
                Some("agents"),
            ),
        ] {
            let args = args.into_iter().map(str::to_owned).collect::<Vec<_>>();
            assert_eq!(
                parse_add_args(&args).unwrap(),
                AddArgs {
                    target: "workstation.coder".into(),
                    label: Some("coder".into()),
                    session: session.map(str::to_owned),
                },
                "{args:?}"
            );
        }
    }

    #[test]
    fn add_parser_leaves_label_unset_without_flag() {
        let parsed = parse_add_args(&["workstation.coder".to_owned()]).unwrap();
        assert_eq!(parsed.label, None);
        assert_eq!(parsed.session, None);
    }

    #[test]
    fn default_label_uses_ssh_host_and_non_default_session() {
        for (target, session, label) in [
            ("workbox", "default", "workbox"),
            ("dev@workbox", "default", "workbox"),
            ("workbox", "agents", "workbox/agents"),
            ("ssh://workbox", "default", "workbox"),
            ("ssh://dev@workbox:2222", "default", "workbox"),
            ("ssh://dev@[::1]:2222", "agents", "::1/agents"),
            ("ssh://dev@workbox/", "default", "workbox"),
            ("ssh://dev@workbox:2222/", "agents", "workbox/agents"),
        ] {
            assert_eq!(default_label(target, session), label, "{target} {session}");
        }
    }

    #[test]
    fn default_label_must_be_unique_and_fit() {
        let mut catalog = EndpointCatalog::default();
        catalog.add_ssh("workbox", "workbox", "default").unwrap();

        assert!(check_default_label(&catalog, "workbox/agents").is_ok());
        let duplicate = check_default_label(&catalog, "workbox").unwrap_err();
        assert!(duplicate.contains("--label"), "{duplicate}");
        let long = check_default_label(&catalog, &"h".repeat(MAX_LABEL_BYTES + 1)).unwrap_err();
        assert!(long.contains("--label"), "{long}");
    }

    #[test]
    fn add_parser_rejects_incomplete_duplicate_and_extra_arguments() {
        for args in [
            vec![],
            vec!["--label", "coder"],
            vec!["workstation.coder", "--label"],
            vec!["workstation.coder", "--label", "coder", "--remote-session"],
            vec!["--label", "coder", "--label", "other", "workstation.coder"],
            vec![
                "workstation.coder",
                "--label",
                "coder",
                "--remote-session",
                "a",
                "--remote-session",
                "b",
            ],
            vec!["--label", "coder", "workstation.coder", "other-host"],
            vec!["--unknown", "workstation.coder", "--label", "coder"],
            vec!["--label", "--remote-session", "agents", "workstation.coder"],
        ] {
            let args = args.into_iter().map(str::to_owned).collect::<Vec<_>>();
            assert!(parse_add_args(&args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn profile_id_parser_rejects_target_text() {
        assert!(one_profile_id(&["build.example".into()], "usage")
            .unwrap()
            .is_none());
    }

    #[test]
    fn list_rows_do_not_have_credential_fields() {
        let encoded = serde_json::to_string(&MachineListRow {
            id: "0123456789abcdef0123456789abcdef",
            label: "Build",
            target: "dev@build",
            session: "agents",
            enabled: true,
            selected: false,
        })
        .unwrap();
        assert!(!encoded.contains("password"));
        assert!(!encoded.contains("key"));
    }

    #[test]
    fn remote_session_picker_chinese_lines_fit_the_english_widths() {
        // The picker erases itself by moving up a fixed number of lines, so a
        // translated line must never be wider than the English line it replaces.
        // The widths are measured on the lines that the picker prints.
        let targets = [
            "build",
            "very-long-build-host-name.example.internal",
            "构建机",
        ];
        let picker_lines = || {
            (
                crate::i18n::tr("↑/↓ select · Enter confirm · Esc cancel").to_owned(),
                targets.map(|target| crate::i18n::trf("Running sessions on {0}:", &[target])),
            )
        };
        let width = |text: &str| unicode_width::UnicodeWidthStr::width(text);
        let english = {
            let _restore = crate::i18n::testing::RestoreLang::new(crate::i18n::Lang::En);
            picker_lines()
        };
        let chinese = {
            let _restore = crate::i18n::testing::RestoreLang::new(crate::i18n::Lang::Zh);
            picker_lines()
        };
        assert!(width(&chinese.0) <= width(&english.0), "{:?}", english.0);
        for (chinese, english) in chinese.1.iter().zip(english.1.iter()) {
            assert!(width(chinese) <= width(english), "{chinese}");
        }
    }

    /// Keeps only the ANSI control sequences, dropping the text between them.
    fn control_sequences(rendered: &str) -> String {
        let mut sequences = String::new();
        let mut chars = rendered.chars();
        while let Some(ch) = chars.next() {
            if ch == '\x1b' {
                sequences.push(ch);
                for next in chars.by_ref() {
                    sequences.push(next);
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        }
        sequences
    }

    /// Splits rendered text into lines without its ANSI control sequences.
    fn plain_lines(rendered: &str) -> Vec<String> {
        let mut lines = vec![String::new()];
        let mut chars = rendered.chars();
        while let Some(ch) = chars.next() {
            if ch == '\x1b' {
                // Skip the control sequence up to its final letter.
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else if ch == '\r' {
                // The line ending is completed by the following newline.
            } else if ch == '\n' {
                lines.push(String::new());
            } else {
                lines.last_mut().unwrap().push(ch);
            }
        }
        lines
    }

    #[test]
    fn remote_session_picker_translates_only_its_own_two_lines() {
        let sessions = ["first", "second", "third"].map(str::to_string);
        let render = |lang: crate::i18n::Lang, redraw: bool| {
            let _restore = crate::i18n::testing::RestoreLang::new(lang);
            let mut bytes = Vec::new();
            render_remote_session_picker(&mut bytes, "build", &sessions, 1, redraw).unwrap();
            String::from_utf8(bytes).unwrap()
        };
        let english = render(crate::i18n::Lang::En, false);
        let chinese = render(crate::i18n::Lang::Zh, false);
        assert_eq!(
            plain_lines(&english),
            [
                "Running sessions on build:",
                "  first",
                "> second",
                "  third",
                "↑/↓ select · Enter confirm · Esc cancel",
                "",
            ]
        );
        assert_eq!(
            plain_lines(&chinese),
            [
                "正在 build 上运行的会话：",
                "  first",
                "> second",
                "  third",
                "↑/↓ 选择，Enter 确认，Esc 取消",
                "",
            ]
        );
        // Styling, erasing and the move-up of a redraw must not depend on the language.
        for redraw in [false, true] {
            let english = render(crate::i18n::Lang::En, redraw);
            let chinese = render(crate::i18n::Lang::Zh, redraw);
            assert_eq!(control_sequences(&english), control_sequences(&chinese));
            assert_eq!(
                control_sequences(&english).starts_with(&format!("\x1b[{}A", sessions.len() + 2)),
                redraw
            );
        }
    }

    // The expected English text is the sentence of the upstream Herdr source:
    // the command that adds a remote machine in src/cli/machine.rs. The error
    // text stands for what the failing step reports.
    #[test]
    fn machine_not_saved_line_keeps_the_upstream_sentence() {
        let error = std::io::Error::other("boom");
        crate::i18n::testing::assert_two_part_message(
            || machine_not_saved_line(&error),
            &["error: ", "; machine was not saved"],
            &format!("error: {error}; machine was not saved"),
        );
        let error = "boom".to_owned();
        crate::i18n::testing::assert_two_part_message(
            || machine_not_saved_line(&error),
            &["error: ", "; machine was not saved"],
            &format!("error: {error}; machine was not saved"),
        );
    }

    // The expected English text is the sentence of the upstream Herdr source:
    // the command that adds a remote machine in src/cli/machine.rs.
    #[test]
    fn remote_prepared_error_keeps_the_upstream_sentence() {
        let error = std::io::Error::other("boom");
        crate::i18n::testing::assert_two_part_message(
            || remote_prepared_error(std::io::Error::other("boom")).to_string(),
            &["remote prepared, but machine was not saved: "],
            &format!("remote prepared, but machine was not saved: {error}"),
        );
    }
}
