//! Runs an [`Action`], wherever it came from.

use aerolith_config::Config;
use aerolith_types::{Action, Panel, ServiceCommand};
use smithay::input::pointer::{CursorIcon, CursorImageStatus};
use smithay::utils::Point;

use crate::state::Aerolith;

impl Aerolith {
    /// From a key binding: actions that end the session ask first.
    pub fn run_bound(&mut self, action: Action) {
        let ends = matches!(action, Action::Quit | Action::Reboot | Action::PowerOff);
        if ends && self.config.general.confirm_exit {
            self.open_panel(Panel::Session);
        } else {
            self.run_action(action);
        }
    }

    pub fn run_action(&mut self, action: Action) {
        use aerolith_layout::FullscreenKind::{Full, Maximized};
        if self.lock.is_locked() && !harmless_when_locked(&action) {
            return;
        }
        self.expect_osd(&action);
        let focused = self.layout.focused();
        let workspace_before = self.focused_output().map(|i| self.outputs[i].workspace);
        let output_before = self.focused_output();
        match action {
            Action::None => return,
            Action::Spawn(command) => return self.spawn(&command),
            Action::LaunchApp(id) => return self.launch_app(&id),

            Action::CloseWindow => return self.close_window(focused),
            Action::CloseWindowById(id) => return self.close_window(Some(id)),
            Action::FocusWindow(id) => self.layout.focus(id),
            Action::SendWindow { id, workspace } => {
                self.layout.move_to_workspace(id, workspace, false);
                return self.apply_layout();
            }
            Action::Focus(dir) => self.layout.focus_direction(dir),
            Action::FocusNext => self.layout.focus_step(true),
            Action::FocusPrevious => self.layout.focus_step(false),
            Action::FocusLast => self.layout.focus_last(),
            Action::Move(dir) => self.layout.move_direction(dir),
            Action::ResizeWidth(n) => self.layout.resize_focused(n, 0),
            Action::ResizeHeight(n) => self.layout.resize_focused(0, n),
            Action::ToggleFloating => {
                if let Some(id) = focused {
                    self.layout.toggle_floating(id);
                }
            }
            Action::ToggleFullscreen | Action::ToggleMaximize => {
                let kind = if action == Action::ToggleFullscreen {
                    Full
                } else {
                    Maximized
                };
                if let Some(id) = focused {
                    let on = self.layout.fullscreen(id) == Some(kind);
                    self.layout.set_fullscreen(id, (!on).then_some(kind));
                }
            }
            Action::ToggleSplit => self.layout.toggle_split(),
            Action::CycleLayout => self.layout.cycle_layout(),

            Action::Workspace(n) => self.layout.show_workspace(n),
            Action::WorkspaceNext => self.layout.show_workspace_step(true),
            Action::WorkspacePrevious => self.layout.show_workspace_step(false),
            Action::WorkspaceLast => self.layout.show_last_workspace(),
            Action::MoveToWorkspace(n) => {
                if let Some(id) = focused {
                    self.layout.move_to_workspace(id, n, false);
                }
            }
            Action::TakeToWorkspace(n) => {
                if let Some(id) = focused {
                    self.layout.move_to_workspace(id, n, true);
                }
            }
            Action::FocusOutput(dir) => {
                if let Some(name) = self.layout.output_in_direction(dir) {
                    self.layout.focus_output(&name);
                }
            }
            Action::MoveToOutput(dir) => {
                if let Some(id) = focused {
                    self.layout.move_to_output(id, dir);
                }
            }
            Action::ToggleHatch => self.layout.toggle_hatch(),
            Action::ParkWindow => {
                if let Some(id) = focused {
                    self.layout.toggle_parked(id);
                }
            }

            Action::Panel(panel) => return self.toggle_panel(panel),
            Action::ClosePanel => return self.close_panel(),
            Action::DismissNotifications => return self.dismiss_all_notices(),
            Action::ActivateNotification(id) => return self.invoke_notice(id, "default".into()),
            Action::DismissNotification(id) => return self.close_notice(id, false),
            Action::InvokeNotification { id, key } => return self.invoke_notice(id, key),
            Action::ToggleDoNotDisturb => {
                let m = &mut self.shell.ui.model;
                m.do_not_disturb = !m.do_not_disturb;
                self.shell.ui.model_changed();
                return self.shell_dirty_all();
            }

            Action::Volume(n) => return self.services.send(ServiceCommand::AdjustVolume(n)),
            Action::SetVolume(n) => return self.services.send(ServiceCommand::SetVolume(n)),
            Action::ToggleMute => return self.services.send(ServiceCommand::ToggleMute),
            Action::ToggleMicMute => return self.services.send(ServiceCommand::ToggleMicMute),
            Action::SetAudioOutput(id) => {
                return self.services.send(ServiceCommand::SetAudioOutput(id));
            }
            Action::Brightness(n) => {
                return self.services.send(ServiceCommand::AdjustBrightness(n));
            }
            Action::SetBrightness(n) => {
                return self.services.send(ServiceCommand::SetBrightness(n));
            }
            Action::MediaPlayPause => return self.services.send(ServiceCommand::MediaPlayPause),
            Action::MediaNext => return self.services.send(ServiceCommand::MediaNext),
            Action::MediaPrevious => return self.services.send(ServiceCommand::MediaPrevious),
            Action::ToggleWifi => return self.services.send(ServiceCommand::ToggleWifi),
            Action::ToggleBluetooth => return self.services.send(ServiceCommand::ToggleBluetooth),
            Action::ConnectWifi(ssid) => {
                return self.services.send(ServiceCommand::ConnectWifi(ssid));
            }
            Action::ToggleBluetoothDevice(a) => {
                return self.services.send(ServiceCommand::ToggleBluetoothDevice(a));
            }

            Action::Screenshot => return self.screenshot_output(),
            Action::ScreenshotWindow => return self.screenshot_window(focused),
            Action::ScreenshotRegion => {
                self.close_panel();
                self.region = Some(Default::default());
                self.cursor_status = CursorImageStatus::Named(CursorIcon::Crosshair);
                return self.queue_redraw_all();
            }

            Action::Lock => {
                self.lock_session();
                return;
            }
            Action::Suspend => return self.services.send(ServiceCommand::Suspend),
            Action::Reboot => return self.services.send(ServiceCommand::Reboot),
            Action::PowerOff => return self.services.send(ServiceCommand::PowerOff),
            Action::Quit => return self.signal.stop(),
            Action::DisplaysOff => return self.set_displays(false),

            Action::SetScheme(id) => return self.set_config("theme.scheme", &id),
            Action::SetConfig { key, value } => return self.set_config(&key, &value),
            Action::ReloadConfig => return self.reload_config(),
            Action::SwitchVt(n) => return self.backend.change_vt(n),
        }
        // A window or workspace action: the panel it was picked from is done.
        self.close_panel();
        self.layer_focus = None;
        self.apply_layout();
        self.follow_with_pointer(output_before, workspace_before);
        self.refresh_pointer();
    }

    /// The pointer goes along to another output, so that the next mouse
    /// movement does not take the focus back.
    fn follow_with_pointer(&mut self, output: Option<usize>, _workspace: Option<u32>) {
        let now = self.focused_output();
        if now == output || !self.config.general.focus_follows_mouse {
            return;
        }
        if let Some(i) = now
            && self.output_at(self.pointer_pos) != Some(i)
        {
            let (x, y) = self.outputs[i].rect().center();
            self.set_pointer_pos(Point::from((x as f64, y as f64)));
            self.queue_redraw_all();
        }
    }

    fn close_window(&mut self, id: Option<aerolith_types::WindowId>) {
        if let Some(w) = id.and_then(|id| self.windows.get(&id)) {
            w.toplevel().send_close();
        }
    }

    pub fn set_config(&mut self, key: &str, value: &str) {
        match Config::set(&self.config_path, key, value) {
            Ok(()) => self.reload_config(),
            Err(err) => self.tell_user("The setting was not changed", &err),
        }
    }

    fn launch_app(&mut self, id: &str) {
        let apps = self.shell.ui.model.apps.clone();
        let Some(app) = apps.iter().find(|a| a.id == id) else {
            return self.tell_user(
                "Not found",
                &format!("There is no application called {id}."),
            );
        };
        self.shell.ui.launched(id);
        self.close_panel();
        if app.terminal {
            let terminal = self.config.general.terminal.clone();
            self.spawn(&format!("{terminal} -e {}", app.exec));
        } else {
            self.spawn(&app.exec);
        }
    }
}

fn harmless_when_locked(action: &Action) -> bool {
    use Action as A;
    matches!(
        action,
        A::Volume(_)
            | A::SetVolume(_)
            | A::ToggleMute
            | A::ToggleMicMute
            | A::Brightness(_)
            | A::SetBrightness(_)
            | A::MediaPlayPause
            | A::MediaNext
            | A::MediaPrevious
            | A::Suspend
            | A::PowerOff
            | A::Reboot
            | A::DisplaysOff
            | A::SwitchVt(_)
            | A::Lock
    )
}
