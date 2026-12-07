use std::io::IsTerminal as _;

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ClientGlobalMenuAction {
    Binding(crate::input::KeybindAction),
    SwitchDisplayMode,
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

#[cfg(test)]
pub(super) fn global_menu_items(
    snapshot: &ClientShellSnapshot,
) -> Vec<(&'static str, ClientGlobalMenuAction)> {
    global_menu_items_for_mode(snapshot, crate::client::DisplayMode::Tui)
}

pub(super) fn global_menu_items_for_mode(
    snapshot: &ClientShellSnapshot,
    display_mode: crate::client::DisplayMode,
) -> Vec<(&'static str, ClientGlobalMenuAction)> {
    let switch_label = match display_mode {
        crate::client::DisplayMode::Tui => crate::i18n::tr("switch to GUI"),
        crate::client::DisplayMode::Gui => crate::i18n::tr("switch to terminal"),
    };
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
        (switch_label, ClientGlobalMenuAction::SwitchDisplayMode),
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
        let mode = self.config.display_mode;
        let item_count = self
            .snapshot
            .as_deref()
            .map(|snapshot| global_menu_items_for_mode(snapshot, mode))
            .map_or(0, |items| items.len());
        let Some(ClientShellOverlay::GlobalMenu(menu)) = self.overlay.as_mut() else {
            return;
        };
        menu.highlighted = (menu.highlighted as isize + delta)
            .clamp(0, item_count.saturating_sub(1) as isize) as usize;
    }

    pub(crate) fn is_gui_mode(&self) -> bool {
        self.config.display_mode == crate::client::DisplayMode::Gui
    }

    /// Derives matching `Color::Reset` foreground/background colors from the active Herdr theme
    /// so GUI chrome and terminal panes stay visually cohesive regardless of OS light/dark mode.
    /// Returns `None` for the `terminal` theme, letting the GUI follow the OS theme.
    pub(crate) fn gui_surface_colors(&self) -> Option<crate::client::gui::GuiSurfaceColors> {
        let ratatui::style::Color::Rgb(pr, pg, pb) = self.config.palette.panel_bg else {
            return None;
        };
        let lum = u32::from(pr) * 299 + u32::from(pg) * 587 + u32::from(pb) * 114;
        let dark = lum < 128_000;
        let bg = if dark {
            (
                (u16::from(pr) * 4 / 5) as u8,
                (u16::from(pg) * 4 / 5) as u8,
                (u16::from(pb) * 4 / 5) as u8,
            )
        } else {
            (
                (u16::from(pr) + (255 - u16::from(pr)) / 2) as u8,
                (u16::from(pg) + (255 - u16::from(pg)) / 2) as u8,
                (u16::from(pb) + (255 - u16::from(pb)) / 2) as u8,
            )
        };
        let fg = match self.config.palette.text {
            ratatui::style::Color::Rgb(tr, tg, tb) => (tr, tg, tb),
            _ if dark => (0xCD, 0xD6, 0xF4),
            _ => (0x4C, 0x4F, 0x69),
        };
        Some(crate::client::gui::GuiSurfaceColors { fg, bg, dark })
    }

    pub(super) fn activate_global_menu_item(
        &mut self,
        index: usize,
        outcome: &mut ClientShellInput,
    ) {
        let mode = self.config.display_mode;
        let Some(action) = self.snapshot.as_deref().and_then(|snapshot| {
            global_menu_items_for_mode(snapshot, mode)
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
            ClientGlobalMenuAction::SwitchDisplayMode => {
                self.trigger_switch_display_mode(outcome);
            }
            ClientGlobalMenuAction::WhatsNew => self.open_release_notes(),
            ClientGlobalMenuAction::OpenNavigator => self.open_navigator_overlay(),
            ClientGlobalMenuAction::StopServer => {
                self.overlay = Some(ClientShellOverlay::ConfirmStopServer);
            }
        }
        outcome.repaint = true;
    }

    pub(super) fn trigger_switch_display_mode(&mut self, outcome: &mut ClientShellInput) {
        match self.config.display_mode {
            crate::client::DisplayMode::Tui => {
                match crate::platform::probe_graphical_environment() {
                    Ok(()) => {
                        outcome.switch_display_mode = Some(crate::client::DisplayMode::Gui);
                    }
                    Err(err) => {
                        self.receive_display_mode_unavailable(err.message().to_string());
                    }
                }
            }
            crate::client::DisplayMode::Gui => {
                if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
                    outcome.switch_display_mode = Some(crate::client::DisplayMode::Tui);
                } else {
                    self.receive_display_mode_unavailable(
                        crate::i18n::tr(
                            "cannot switch to terminal mode without an attached interactive terminal",
                        )
                        .to_string(),
                    );
                }
            }
        }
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

    pub(crate) fn gui_cursor_kind_at(
        &self,
        col: u16,
        row: u16,
    ) -> crate::client::gui::GuiCursorKind {
        use crate::client::gui::GuiCursorKind;

        if let Some(drag) = self.chrome_drag.as_ref() {
            return match drag {
                ClientChromeDrag::SidebarWidth => GuiCursorKind::ColResize,
                ClientChromeDrag::SidebarSection => GuiCursorKind::RowResize,
                ClientChromeDrag::PaneSplit { hit, .. } => match hit.direction {
                    crate::protocol::PaneSurfaceSplitDirection::Horizontal => {
                        GuiCursorKind::ColResize
                    }
                    crate::protocol::PaneSurfaceSplitDirection::Vertical => {
                        GuiCursorKind::RowResize
                    }
                },
                _ => GuiCursorKind::Default,
            };
        }

        let point = (col, row);
        if self
            .link_hover
            .as_ref()
            .is_some_and(|hover| !hover.regions.is_empty())
        {
            return GuiCursorKind::Pointer;
        }

        if self.overlay.is_some() {
            if contains(self.hits.navigator_search, point)
                || contains(self.hits.worktree_search, point)
            {
                return GuiCursorKind::Text;
            }
            let clickable_overlay = contains(self.hits.overlay_primary, point)
                || contains(self.hits.overlay_clear, point)
                || contains(self.hits.overlay_cancel, point)
                || self
                    .hits
                    .global_menu_rows
                    .iter()
                    .any(|(r, _)| contains(*r, point))
                || self
                    .hits
                    .context_menu_rows
                    .iter()
                    .any(|(r, _)| contains(*r, point))
                || self
                    .hits
                    .onboarding_language_rows
                    .iter()
                    .any(|(r, _)| contains(*r, point))
                || self
                    .hits
                    .settings_tabs
                    .iter()
                    .any(|(r, _)| contains(*r, point))
                || self
                    .hits
                    .settings_choices
                    .iter()
                    .any(|(r, _)| contains(*r, point))
                || self
                    .hits
                    .navigator_rows
                    .iter()
                    .any(|(r, _)| contains(*r, point))
                || self
                    .hits
                    .worktree_rows
                    .iter()
                    .any(|(r, _)| contains(*r, point));
            return if clickable_overlay {
                GuiCursorKind::Pointer
            } else {
                GuiCursorKind::Default
            };
        }

        if contains(self.hits.sidebar_divider, point) {
            return GuiCursorKind::ColResize;
        }
        if contains(self.hits.sidebar_section_divider, point) {
            return GuiCursorKind::RowResize;
        }
        if let Some(split) = self
            .hits
            .pane_splits
            .iter()
            .find(|split| contains(split.hit_rect, point))
        {
            return match split.direction {
                crate::protocol::PaneSurfaceSplitDirection::Horizontal => GuiCursorKind::ColResize,
                crate::protocol::PaneSurfaceSplitDirection::Vertical => GuiCursorKind::RowResize,
            };
        }

        if contains(self.hits.notification_toast, point)
            || contains(self.hits.global_launcher, point)
            || contains(self.hits.sidebar_toggle, point)
            || contains(self.hits.new_workspace, point)
            || contains(self.hits.new_tab, point)
            || contains(self.hits.agent_sort_toggle, point)
            || contains(self.hits.tab_scroll_left, point)
            || contains(self.hits.tab_scroll_right, point)
            || contains(self.hits.mobile_switch, point)
            || contains(self.hits.mobile_close, point)
            || self.hits.tabs.iter().any(|(r, _)| contains(*r, point))
            || self
                .hits
                .workspaces
                .iter()
                .any(|hit| contains(hit.rect, point))
            || self.hits.agents.iter().any(|(r, _)| contains(*r, point))
            || self
                .hits
                .endpoint_agents
                .iter()
                .any(|(r, _, _)| contains(*r, point))
            || self
                .hits
                .machines
                .iter()
                .any(|hit| contains(hit.rect, point))
            || self
                .hits
                .mobile_targets
                .iter()
                .any(|(r, _)| contains(*r, point))
        {
            return GuiCursorKind::Pointer;
        }

        if let Some(popup) = self.hits.popup.as_ref() {
            if contains(popup.inner_rect, point) {
                return if popup.mouse_reporting {
                    GuiCursorKind::Default
                } else {
                    GuiCursorKind::Text
                };
            }
            if contains(popup.rect, point) {
                return GuiCursorKind::Default;
            }
        }

        if let Some(pane) = self
            .hits
            .panes
            .iter()
            .find(|pane| contains(pane.inner_rect, point))
        {
            return if pane.mouse_reporting {
                GuiCursorKind::Default
            } else {
                GuiCursorKind::Text
            };
        }

        GuiCursorKind::Default
    }
}
