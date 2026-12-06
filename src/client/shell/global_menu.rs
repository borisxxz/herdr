use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ClientGlobalMenuAction {
    Binding(crate::input::KeybindAction),
    WhatsNew,
    StopServer,
    OpenNavigator,
}

pub(super) fn global_menu_attention(snapshot: &ClientShellSnapshot) -> bool {
    snapshot.update_available.is_some() || snapshot.integration_updates_available
}

pub(super) fn global_menu_item_has_badge(
    snapshot: &ClientShellSnapshot,
    action: ClientGlobalMenuAction,
) -> bool {
    (action == ClientGlobalMenuAction::WhatsNew && snapshot.update_available.is_some())
        || (action == ClientGlobalMenuAction::Binding(crate::input::KeybindAction::Settings)
            && snapshot.integration_updates_available)
}

pub(super) fn global_menu_items(
    snapshot: &ClientShellSnapshot,
) -> Vec<(&'static str, ClientGlobalMenuAction)> {
    let mut items = vec![
        (
            crate::i18n::tr("search"),
            ClientGlobalMenuAction::OpenNavigator,
        ),
        (
            crate::i18n::tr("settings"),
            ClientGlobalMenuAction::Binding(crate::input::KeybindAction::Settings),
        ),
        (
            crate::i18n::tr("keybinds"),
            ClientGlobalMenuAction::Binding(crate::input::KeybindAction::Help),
        ),
        (
            crate::i18n::tr("reload config"),
            ClientGlobalMenuAction::Binding(crate::input::KeybindAction::ReloadConfig),
        ),
    ];
    if snapshot.update_available.is_some() || snapshot.latest_release_notes_available {
        items.push((
            if snapshot.update_available.is_some() {
                crate::i18n::tr("update ready")
            } else {
                crate::i18n::tr("what's new")
            },
            ClientGlobalMenuAction::WhatsNew,
        ));
    }
    items.push((
        crate::i18n::tr("detach"),
        ClientGlobalMenuAction::Binding(crate::input::KeybindAction::Detach),
    ));
    items.push((
        crate::i18n::tr("exit server"),
        ClientGlobalMenuAction::StopServer,
    ));
    items
}

impl ClientShellState {
    pub(super) fn toggle_global_menu(&mut self) {
        if matches!(self.overlay, Some(ClientShellOverlay::GlobalMenu(_))) {
            self.overlay = None;
        } else {
            self.overlay = Some(ClientShellOverlay::GlobalMenu(ClientGlobalMenuOverlay {
                highlighted: 0,
            }));
        }
    }

    pub(super) fn move_global_menu_selection(&mut self, delta: isize) {
        let item_count = self
            .snapshot
            .as_deref()
            .map(global_menu_items)
            .map_or(0, |items| items.len());
        let Some(ClientShellOverlay::GlobalMenu(menu)) = self.overlay.as_mut() else {
            return;
        };
        menu.highlighted = (menu.highlighted as isize + delta)
            .clamp(0, item_count.saturating_sub(1) as isize) as usize;
    }

    pub(super) fn activate_global_menu_item(
        &mut self,
        index: usize,
        outcome: &mut ClientShellInput,
    ) {
        let Some(action) = self.snapshot.as_deref().and_then(|snapshot| {
            global_menu_items(snapshot)
                .get(index)
                .map(|(_, action)| *action)
        }) else {
            return;
        };
        if action == ClientGlobalMenuAction::WhatsNew
            && self
                .snapshot
                .as_deref()
                .and_then(|snapshot| snapshot.release_notes.as_ref())
                .is_none()
        {
            return;
        }
        self.overlay = None;
        match action {
            ClientGlobalMenuAction::Binding(binding) => {
                self.record_binding(crate::input::KeybindMatch::Action(binding), outcome)
            }
            ClientGlobalMenuAction::WhatsNew => self.open_release_notes(),
            ClientGlobalMenuAction::OpenNavigator => self.open_navigator_overlay(),
            ClientGlobalMenuAction::StopServer => {
                self.overlay = Some(ClientShellOverlay::ConfirmStopServer);
            }
        }
        outcome.repaint = true;
    }

    pub(super) fn accept_stop_server_confirmation(&mut self, outcome: &mut ClientShellInput) {
        if !matches!(self.overlay, Some(ClientShellOverlay::ConfirmStopServer)) {
            return;
        }
        self.overlay = None;
        // The server saves the session and shuts down. This client must
        // exit too: a live client would immediately respawn the server
        // through its keep-alive, undoing the stop.
        match crate::session::stop_active_server() {
            Ok(()) => outcome.detach = true,
            Err(error) => {
                self.receive_endpoint_unavailable(error);
            }
        }
        outcome.repaint = true;
    }
}
