use std::io;

use super::registry::{integration_target_label, integration_target_supported};
use super::targets::{
    install_antigravity_cli, install_claude, install_codex, install_copilot, install_cursor,
    install_devin, install_droid, install_grok, install_hermes, install_kilo, install_kimi,
    install_letta, install_mastracode, install_omp, install_opencode, install_pi, install_qodercli,
    install_qwen, uninstall_antigravity_cli, uninstall_claude, uninstall_codex, uninstall_copilot,
    uninstall_cursor, uninstall_devin, uninstall_droid, uninstall_grok, uninstall_hermes,
    uninstall_kilo, uninstall_kimi, uninstall_letta, uninstall_mastracode, uninstall_omp,
    uninstall_opencode, uninstall_pi, uninstall_qodercli, uninstall_qwen,
};
use super::version::{agent_version_requirement, enforce_agent_version};
use super::{KIMI_MIN_VERSION, PI_EXTENSION_INSTALL_NAME};

pub(crate) fn install_target(
    target: crate::api::schema::IntegrationTarget,
) -> io::Result<Vec<String>> {
    let result = install_target_inner(target);
    let outcome = if result.is_ok() { "ok" } else { "error" };
    crate::logging::integration_action("install", integration_target_label(target), outcome);
    result
}

/// Experimental Letta install that bypasses the frozen client endpoint
/// `IntegrationTarget` enum. Fold into the agent registry when it lands.
pub(crate) fn install_experimental_letta() -> io::Result<Vec<String>> {
    let result = install_letta().map(|installed| {
        vec![
            crate::i18n::trf(
                "installed letta integration hook to {0}",
                &[&installed.hook_path.display().to_string()],
            ),
            crate::i18n::trf(
                "ensured letta settings at {0}",
                &[&installed.settings_path.display().to_string()],
            ),
        ]
    });
    let outcome = if result.is_ok() { "ok" } else { "error" };
    crate::logging::integration_action("install", "letta", outcome);
    result
}

/// Experimental Letta uninstall counterpart.
pub(crate) fn uninstall_experimental_letta() -> io::Result<Vec<String>> {
    let result = uninstall_letta().map(|result| {
        let mut messages = Vec::new();
        if result.removed_hook_file {
            messages.push(crate::i18n::trf(
                "removed letta hook at {0}",
                &[&result.hook_path.display().to_string()],
            ));
        } else {
            messages.push(crate::i18n::trf(
                "no letta hook found at {0}",
                &[&result.hook_path.display().to_string()],
            ));
        }
        if result.updated_settings {
            messages.push(crate::i18n::trf(
                "removed herdr letta hook entry from {0}",
                &[&result.settings_path.display().to_string()],
            ));
        } else {
            messages.push(crate::i18n::trf(
                "no herdr letta hook entry found in {0}",
                &[&result.settings_path.display().to_string()],
            ));
        }
        messages
    });
    let outcome = if result.is_ok() { "ok" } else { "error" };
    crate::logging::integration_action("uninstall", "letta", outcome);
    result
}

fn install_target_inner(target: crate::api::schema::IntegrationTarget) -> io::Result<Vec<String>> {
    if !integration_target_supported(target) {
        return Err(io::Error::other(crate::i18n::trf(
            "{0} integration is not supported on Windows",
            &[integration_target_label(target)],
        )));
    }

    let version_warning = match agent_version_requirement(target) {
        Some(requirement) => enforce_agent_version(&requirement)?,
        None => None,
    };

    let mut messages = match target {
        crate::api::schema::IntegrationTarget::Pi => {
            let path = install_pi()?;
            vec![crate::i18n::trf(
                "installed pi integration to {0}",
                &[&path.display().to_string()],
            )]
        }
        crate::api::schema::IntegrationTarget::Omp => {
            let installed = install_omp()?;
            let mut messages = Vec::new();
            if installed.removed_legacy_pi_extension {
                messages.push(crate::i18n::trf(
                    "removed legacy pi integration from omp extension directory at {0}",
                    &[&installed
                        .extension_path
                        .with_file_name(PI_EXTENSION_INSTALL_NAME)
                        .display()
                        .to_string()],
                ));
            }
            messages.push(crate::i18n::trf(
                "installed omp integration to {0}",
                &[&installed.extension_path.display().to_string()],
            ));
            messages
        }
        crate::api::schema::IntegrationTarget::Claude => {
            let installed = install_claude()?;
            vec![
                crate::i18n::trf(
                    "installed claude integration hook to {0}",
                    &[&installed.hook_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "ensured claude settings at {0}",
                    &[&installed.settings_path.display().to_string()],
                ),
            ]
        }
        crate::api::schema::IntegrationTarget::Codex => {
            let installed = install_codex()?;
            vec![
                crate::i18n::trf(
                    "installed codex integration hook to {0}",
                    &[&installed.hook_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "ensured codex hooks at {0}",
                    &[&installed.hooks_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "ensured codex config at {0}",
                    &[&installed.config_path.display().to_string()],
                ),
            ]
        }
        crate::api::schema::IntegrationTarget::Copilot => {
            let installed = install_copilot()?;
            vec![
                crate::i18n::trf(
                    "installed copilot integration hook to {0}",
                    &[&installed.hook_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "ensured copilot settings at {0}",
                    &[&installed.settings_path.display().to_string()],
                ),
            ]
        }
        crate::api::schema::IntegrationTarget::Devin => {
            let installed = install_devin()?;
            vec![
                crate::i18n::trf(
                    "installed devin integration hook to {0}",
                    &[&installed.hook_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "ensured devin settings at {0}",
                    &[&installed.settings_path.display().to_string()],
                ),
            ]
        }
        crate::api::schema::IntegrationTarget::Kimi => {
            let installed = install_kimi()?;
            vec![
                crate::i18n::trf(
                    "installed kimi integration hook to {0}",
                    &[&installed.hook_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "ensured kimi config at {0}",
                    &[&installed.config_path.display().to_string()],
                ),
                crate::i18n::trf("requires kimi code {0} or newer", &[KIMI_MIN_VERSION]),
            ]
        }
        crate::api::schema::IntegrationTarget::Droid => {
            let installed = install_droid()?;
            let mut messages = vec![
                crate::i18n::trf(
                    "installed droid integration hook to {0}",
                    &[&installed.hook_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "ensured droid hooks at {0}",
                    &[&installed.settings_path.display().to_string()],
                ),
            ];
            if installed.updated_legacy_hooks {
                messages.push(crate::i18n::trf(
                    "removed legacy herdr droid hook entries from {0}",
                    &[&installed.hooks_path.display().to_string()],
                ));
            }
            messages
        }
        crate::api::schema::IntegrationTarget::Opencode => {
            let installed = install_opencode()?;
            let mut messages = vec![
                crate::i18n::trf(
                    "installed opencode integration plugin to {0}",
                    &[&installed.plugin_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "installed opencode tui integration plugin to {0}",
                    &[&installed.tui_plugin_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "ensured opencode tui plugin config at {0}",
                    &[&installed.tui_config_path.display().to_string()],
                ),
            ];
            if installed.cli_config_path.is_none() {
                messages.push(
                    crate::i18n::tr(
                        "to enable OpenCode V2, start opencode2 once, then reinstall this integration",
                    )
                        .to_string(),
                );
            }
            messages
        }
        crate::api::schema::IntegrationTarget::Kilo => {
            let installed = install_kilo()?;
            vec![crate::i18n::trf(
                "installed kilo integration plugin to {0}",
                &[&installed.plugin_path.display().to_string()],
            )]
        }
        crate::api::schema::IntegrationTarget::Hermes => {
            let installed = install_hermes()?;
            vec![
                crate::i18n::trf(
                    "installed hermes integration plugin to {0}",
                    &[&installed.plugin_dir.display().to_string()],
                ),
                crate::i18n::trf(
                    "enabled hermes plugin in {0}",
                    &[&installed.config_path.display().to_string()],
                ),
            ]
        }
        crate::api::schema::IntegrationTarget::Qodercli => {
            let installed = install_qodercli()?;
            vec![
                crate::i18n::trf(
                    "installed qodercli integration hook to {0}",
                    &[&installed.hook_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "ensured qodercli settings at {0}",
                    &[&installed.settings_path.display().to_string()],
                ),
            ]
        }
        crate::api::schema::IntegrationTarget::Qwen => {
            let installed = install_qwen()?;
            vec![
                crate::i18n::trf(
                    "installed qwen integration hook to {0}",
                    &[&installed.hook_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "ensured qwen settings at {0}",
                    &[&installed.settings_path.display().to_string()],
                ),
            ]
        }
        crate::api::schema::IntegrationTarget::Cursor => {
            let installed = install_cursor()?;
            vec![
                crate::i18n::trf(
                    "installed cursor integration hook to {0}",
                    &[&installed.hook_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "updated cursor hooks at {0}",
                    &[&installed.hooks_path.display().to_string()],
                ),
            ]
        }
        crate::api::schema::IntegrationTarget::Mastracode => {
            let installed = install_mastracode()?;
            vec![
                crate::i18n::trf(
                    "installed mastracode integration hook to {0}",
                    &[&installed.hook_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "ensured mastracode hooks at {0}",
                    &[&installed.hooks_path.display().to_string()],
                ),
            ]
        }
        crate::api::schema::IntegrationTarget::AntigravityCli => {
            let installed = install_antigravity_cli()?;
            vec![
                crate::i18n::trf(
                    "installed antigravity-cli integration hook to {0}",
                    &[&installed.hook_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "ensured antigravity-cli hooks at {0}",
                    &[&installed.hooks_path.display().to_string()],
                ),
            ]
        }
        crate::api::schema::IntegrationTarget::Grok => {
            let installed = install_grok()?;
            vec![
                crate::i18n::trf(
                    "installed grok integration hook to {0}",
                    &[&installed.hook_path.display().to_string()],
                ),
                crate::i18n::trf(
                    "registered grok hook config at {0}",
                    &[&installed.config_path.display().to_string()],
                ),
            ]
        }
    };

    if let Some(warning) = version_warning {
        messages.push(warning);
    }

    Ok(messages)
}

pub(crate) fn uninstall_target(
    target: crate::api::schema::IntegrationTarget,
) -> io::Result<Vec<String>> {
    let messages = match target {
        crate::api::schema::IntegrationTarget::Pi => {
            let result = uninstall_pi()?;
            if result.removed_extension {
                vec![crate::i18n::trf(
                    "removed pi integration extension at {0}",
                    &[&result.extension_path.display().to_string()],
                )]
            } else {
                vec![crate::i18n::trf(
                    "no pi integration extension found at {0}",
                    &[&result.extension_path.display().to_string()],
                )]
            }
        }
        crate::api::schema::IntegrationTarget::Omp => {
            let result = uninstall_omp()?;
            if result.removed_extension {
                vec![crate::i18n::trf(
                    "removed omp integration extension at {0}",
                    &[&result.extension_path.display().to_string()],
                )]
            } else {
                vec![crate::i18n::trf(
                    "no omp integration extension found at {0}",
                    &[&result.extension_path.display().to_string()],
                )]
            }
        }
        crate::api::schema::IntegrationTarget::Claude => {
            let result = uninstall_claude()?;
            let mut messages = Vec::new();
            if result.removed_hook_file {
                messages.push(crate::i18n::trf(
                    "removed claude hook at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no claude hook found at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            }
            if result.updated_settings {
                messages.push(crate::i18n::trf(
                    "removed herdr claude hook entries from {0}",
                    &[&result.settings_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no herdr claude hook entries found in {0}",
                    &[&result.settings_path.display().to_string()],
                ));
            }
            messages
        }
        crate::api::schema::IntegrationTarget::Codex => {
            let result = uninstall_codex()?;
            let mut messages = Vec::new();
            if result.removed_hook_file {
                messages.push(crate::i18n::trf(
                    "removed codex hook at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no codex hook found at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            }
            if result.updated_hooks {
                messages.push(crate::i18n::trf(
                    "removed herdr codex hook entries from {0}",
                    &[&result.hooks_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no herdr codex hook entries found in {0}",
                    &[&result.hooks_path.display().to_string()],
                ));
            }
            messages.push(crate::i18n::trf(
                "left codex config unchanged at {0}",
                &[&result.config_path.display().to_string()],
            ));
            messages
        }
        crate::api::schema::IntegrationTarget::Copilot => {
            let result = uninstall_copilot()?;
            let mut messages = Vec::new();
            if result.removed_hook_file {
                messages.push(crate::i18n::trf(
                    "removed copilot hook at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no copilot hook found at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            }
            if result.updated_settings {
                messages.push(crate::i18n::trf(
                    "removed herdr copilot hook entries from {0}",
                    &[&result.settings_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no herdr copilot hook entries found in {0}",
                    &[&result.settings_path.display().to_string()],
                ));
            }
            messages
        }
        crate::api::schema::IntegrationTarget::Devin => {
            let result = uninstall_devin()?;
            let mut messages = Vec::new();
            if result.removed_hook_file {
                messages.push(crate::i18n::trf(
                    "removed devin hook at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no devin hook found at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            }
            if result.updated_settings {
                messages.push(crate::i18n::trf(
                    "removed herdr devin hook entries from {0}",
                    &[&result.settings_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no herdr devin hook entries found in {0}",
                    &[&result.settings_path.display().to_string()],
                ));
            }
            messages
        }
        crate::api::schema::IntegrationTarget::Kimi => {
            let result = uninstall_kimi()?;
            let mut messages = Vec::new();
            if result.removed_hook_file {
                messages.push(crate::i18n::trf(
                    "removed kimi hook at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no kimi hook found at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            }
            if result.updated_config {
                messages.push(crate::i18n::trf(
                    "removed herdr kimi hook entries from {0}",
                    &[&result.config_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no herdr kimi hook entries found in {0}",
                    &[&result.config_path.display().to_string()],
                ));
            }
            messages
        }
        crate::api::schema::IntegrationTarget::Droid => {
            let result = uninstall_droid()?;
            let mut messages = Vec::new();
            if result.removed_hook_file {
                messages.push(crate::i18n::trf(
                    "removed droid hook at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no droid hook found at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            }
            if result.updated_hooks {
                messages.push(crate::i18n::trf(
                    "removed legacy herdr droid hook entries from {0}",
                    &[&result.hooks_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no legacy herdr droid hook entries found in {0}",
                    &[&result.hooks_path.display().to_string()],
                ));
            }
            if result.updated_settings {
                messages.push(crate::i18n::trf(
                    "removed herdr droid hook entries from {0}",
                    &[&result.settings_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no herdr droid hook entries found in {0}",
                    &[&result.settings_path.display().to_string()],
                ));
            }
            messages
        }
        crate::api::schema::IntegrationTarget::Opencode => {
            let result = uninstall_opencode()?;
            let mut messages = vec![if result.removed_plugin {
                crate::i18n::trf(
                    "removed opencode integration plugin at {0}",
                    &[&result.plugin_path.display().to_string()],
                )
            } else {
                crate::i18n::trf(
                    "no opencode integration plugin found at {0}",
                    &[&result.plugin_path.display().to_string()],
                )
            }];
            messages.push(if result.removed_tui_plugin {
                crate::i18n::trf(
                    "removed opencode tui integration plugin at {0}",
                    &[&result.tui_plugin_path.display().to_string()],
                )
            } else {
                crate::i18n::trf(
                    "no opencode tui integration plugin found at {0}",
                    &[&result.tui_plugin_path.display().to_string()],
                )
            });
            for path in result.updated_tui_configs {
                messages.push(crate::i18n::trf(
                    "removed herdr opencode plugin entry from {0}",
                    &[&path.display().to_string()],
                ));
            }
            messages
        }
        crate::api::schema::IntegrationTarget::Kilo => {
            let result = uninstall_kilo()?;
            if result.removed_plugin {
                vec![crate::i18n::trf(
                    "removed kilo integration plugin at {0}",
                    &[&result.plugin_path.display().to_string()],
                )]
            } else {
                vec![crate::i18n::trf(
                    "no kilo integration plugin found at {0}",
                    &[&result.plugin_path.display().to_string()],
                )]
            }
        }
        crate::api::schema::IntegrationTarget::Hermes => {
            let result = uninstall_hermes()?;
            let mut messages = Vec::new();
            if result.removed_plugin_dir {
                messages.push(crate::i18n::trf(
                    "removed hermes integration plugin at {0}",
                    &[&result.plugin_dir.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no hermes integration plugin found at {0}",
                    &[&result.plugin_dir.display().to_string()],
                ));
            }
            if result.updated_config {
                messages.push(crate::i18n::trf(
                    "disabled hermes plugin in {0}",
                    &[&result.config_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no hermes plugin entry found in {0}",
                    &[&result.config_path.display().to_string()],
                ));
            }
            messages
        }
        crate::api::schema::IntegrationTarget::Qodercli => {
            let result = uninstall_qodercli()?;
            let mut messages = Vec::new();
            if result.removed_hook_file {
                messages.push(crate::i18n::trf(
                    "removed qodercli hook at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no qodercli hook found at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            }
            if result.updated_settings {
                messages.push(crate::i18n::trf(
                    "removed herdr qodercli hook entries from {0}",
                    &[&result.settings_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no herdr qodercli hook entries found in {0}",
                    &[&result.settings_path.display().to_string()],
                ));
            }
            messages
        }
        crate::api::schema::IntegrationTarget::Qwen => {
            let result = uninstall_qwen()?;
            let mut messages = Vec::new();
            if result.removed_hook_file {
                messages.push(crate::i18n::trf(
                    "removed qwen hook at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no qwen hook found at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            }
            if result.updated_settings {
                messages.push(crate::i18n::trf(
                    "removed herdr qwen hook entries from {0}",
                    &[&result.settings_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no herdr qwen hook entries found in {0}",
                    &[&result.settings_path.display().to_string()],
                ));
            }
            messages
        }
        crate::api::schema::IntegrationTarget::Cursor => {
            let result = uninstall_cursor()?;
            let mut messages = Vec::new();
            if result.removed_hook_file {
                messages.push(crate::i18n::trf(
                    "removed cursor hook at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no cursor hook found at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            }
            if result.updated_hooks {
                messages.push(crate::i18n::trf(
                    "removed herdr cursor hook entries from {0}",
                    &[&result.hooks_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no herdr cursor hook entries found in {0}",
                    &[&result.hooks_path.display().to_string()],
                ));
            }
            messages
        }
        crate::api::schema::IntegrationTarget::Mastracode => {
            let result = uninstall_mastracode()?;
            let mut messages = Vec::new();
            if result.removed_hook_file {
                messages.push(crate::i18n::trf(
                    "removed mastracode hook at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no mastracode hook found at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            }
            if result.updated_hooks {
                messages.push(crate::i18n::trf(
                    "removed herdr mastracode hook entries from {0}",
                    &[&result.hooks_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no herdr mastracode hook entries found in {0}",
                    &[&result.hooks_path.display().to_string()],
                ));
            }
            messages
        }
        crate::api::schema::IntegrationTarget::AntigravityCli => {
            let result = uninstall_antigravity_cli()?;
            let mut messages = Vec::new();
            if result.removed_hook_file {
                messages.push(crate::i18n::trf(
                    "removed antigravity-cli hook at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no antigravity-cli hook found at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            }
            if result.updated_hooks {
                messages.push(crate::i18n::trf(
                    "removed herdr antigravity-cli hook entries from {0}",
                    &[&result.hooks_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no herdr antigravity-cli hook entries found in {0}",
                    &[&result.hooks_path.display().to_string()],
                ));
            }
            messages
        }
        crate::api::schema::IntegrationTarget::Grok => {
            let result = uninstall_grok()?;
            let mut messages = Vec::new();
            if result.removed_hook_file {
                messages.push(crate::i18n::trf(
                    "removed grok hook at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no grok hook found at {0}",
                    &[&result.hook_path.display().to_string()],
                ));
            }
            if result.removed_config_file {
                messages.push(crate::i18n::trf(
                    "removed grok hook config at {0}",
                    &[&result.config_path.display().to_string()],
                ));
            } else {
                messages.push(crate::i18n::trf(
                    "no grok hook config found at {0}",
                    &[&result.config_path.display().to_string()],
                ));
            }
            messages
        }
    };

    crate::logging::integration_action("uninstall", integration_target_label(target), "ok");
    Ok(messages)
}
