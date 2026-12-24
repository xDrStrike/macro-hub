//! Seite „Daemon“.
use crate::app::App;
use crate::daemon;
use crate::theme::*;
use crate::widgets::*;
use eframe::egui::{self, Color32, RichText, Stroke};
use macro_hub_core::i18n::{t, tf};

impl App {
    pub(crate) fn daemon_view(&mut self, ui: &mut egui::Ui, accent: Color32) {
        label_caps(ui, t("common.settings"));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("nav.daemon")).font(semibold(28.0)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        self.daemon_rx.is_none(),
                        egui::Button::new(RichText::new(t("common.refresh")).monospace().size(12.0)),
                    )
                    .clicked()
                {
                    self.daemon_rx = Some(daemon::spawn_query());
                }
            });
        });
        ui.add_space(18.0);
        ui.set_max_width(700.0);
        let Some(st) = self.daemon.clone() else {
            ui.label(RichText::new(t("daemon.querying")).color(MUTED));
            return;
        };
        let busy = self.daemon_rx.is_some();
        let running = st.active == "active";
        let (title, sub) = if running {
            (
                t("daemon.running").to_string(),
                format!(
                    "{}{}",
                    st.since
                        .as_deref()
                        .map(|s| tf("daemon.since", &[("time", s)]))
                        .unwrap_or_default(),
                    st.pid.map(|p| format!(" · PID {p}")).unwrap_or_default()
                ),
            )
        } else if let Some(pid) = st.manual_pid {
            (
                t("daemon.running_manual").to_string(),
                tf("daemon.manual_sub", &[("pid", &pid.to_string())]),
            )
        } else if st.installed {
            (t("daemon.stopped").to_string(), t("daemon.installed").to_string())
        } else {
            (
                t("daemon.not_installed").to_string(),
                t("daemon.unit_not_found").to_string(),
            )
        };
        egui::Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&title).font(semibold(16.0)));
                        ui.label(RichText::new(&sub).monospace().size(12.5).color(MUTED));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(st.installed && !busy, |ui| {
                            if running {
                                if ui
                                    .button(RichText::new(t("daemon.restart")).monospace().size(12.0))
                                    .clicked()
                                {
                                    self.daemon_rx = Some(daemon::spawn_act("restart"));
                                }
                                if ui
                                    .button(RichText::new(t("daemon.stop")).monospace().size(12.0))
                                    .clicked()
                                {
                                    self.daemon_rx = Some(daemon::spawn_act("stop"));
                                }
                            } else if ui
                                .button(RichText::new(t("daemon.start")).monospace().size(12.0))
                                .clicked()
                            {
                                self.daemon_rx = Some(daemon::spawn_act("start"));
                            }
                        });
                    });
                });
            });
        if let Some(e) = &st.error {
            ui.add_space(8.0);
            ui.label(RichText::new(e).color(WARN));
        }
        ui.add_space(22.0);
        if !st.installed {
            ui.label(RichText::new(t("daemon.installation")).font(semibold(16.0)));
            ui.label(RichText::new(t("daemon.install_hint")).color(MUTED));
            ui.add_space(8.0);
            egui::Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, LINE)).corner_radius(4.0).inner_margin(14.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(
                    "cargo install --path crates/macro-hubd --root ~/.local\nmkdir -p ~/.config/systemd/user\ncp contrib/macro-hubd.service ~/.config/systemd/user/\nsystemctl --user enable --now macro-hubd",
                ).monospace().size(13.0).color(Color32::from_rgb(0xc9, 0xc9, 0xcf)));
            });
            return;
        }
        ui.label(RichText::new(t("daemon.behavior")).font(semibold(16.0)));
        ui.add_space(6.0);
        hairline(ui, LINE_SOFT);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.add_space(8.0);
                ui.label(t("daemon.autostart"));
                ui.label(RichText::new(t("daemon.autostart_sub")).color(MUTED).size(13.0));
                ui.add_space(8.0);
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if toggle(ui, st.enabled, accent).clicked() && !busy {
                    self.daemon_rx = Some(daemon::spawn_act(if st.enabled { "disable" } else { "enable" }));
                }
            });
        });
        hairline(ui, LINE_SOFT);
        ui.add_space(6.0);
        ui.label(RichText::new(t("daemon.note")).color(MUTED).size(13.0));
        ui.add_space(22.0);
        ui.label(RichText::new(t("daemon.log")).font(semibold(16.0)));
        ui.add_space(8.0);
        egui::Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, LINE))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if st.log.is_empty() {
                    ui.label(RichText::new(t("daemon.log_empty")).color(MUTED));
                }
                for line in &st.log {
                    ui.label(
                        RichText::new(line)
                            .monospace()
                            .size(12.0)
                            .color(Color32::from_rgb(0xc9, 0xc9, 0xcf)),
                    );
                }
            });
    }
}
