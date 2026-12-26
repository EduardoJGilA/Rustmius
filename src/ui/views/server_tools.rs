//! Agentless Server Monitor & DevOps side panel (Overview, Docker & Systemd, Processes & Ports).

use crate::core::monitor::{OpsAction, ServerSnapshot};
use crate::core::sftp::format_size;
use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Margin, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, vec2,
};
use rust_i18n::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MonitorSubTab {
    #[default]
    Overview,
    Ops,
    Processes,
}

#[derive(Default)]
pub struct MonitorPanelState {
    pub tab: MonitorSubTab,
    pub snapshot: Option<ServerSnapshot>,
    pub loading: bool,
    pub error: Option<String>,
    pub status_msg: Option<String>,
}

pub enum MonitorPanelAction {
    None,
    Refresh,
    Close,
    DockerAction { id: String, action: OpsAction },
    ServiceAction { unit: String, action: OpsAction },
}

fn progress_bar(ui: &mut Ui, label: &str, detail: &str, frac: f32, color: Color32) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .font(theme::semibold(12.0))
                .color(theme::text_primary()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(detail)
                    .font(theme::regular(11.5))
                    .color(theme::text_muted()),
            );
        });
    });
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 7.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(4), theme::shade(22));
    let w = (rect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { 4.0 } else { 0.0 });
    if w > 0.0 {
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min, vec2(w, rect.height())),
            CornerRadius::same(4),
            color,
        );
    }
    ui.add_space(8.0);
}

pub fn render_monitor_panel(
    ui: &mut Ui,
    title: &str,
    state: &mut MonitorPanelState,
) -> MonitorPanelAction {
    let mut action = MonitorPanelAction::None;
    let rect = ui.max_rect();
    ui.painter().rect_filled(rect, 0.0, theme::sidebar_bg());
    ui.painter().vline(
        rect.left() + 0.5,
        rect.y_range(),
        Stroke::new(1.0, theme::separator()),
    );

    let inner = rect.shrink2(vec2(14.0, 12.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));

    // Header
    child.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{} · {title}", &*t!("monitor_title")))
                .font(theme::semibold(13.5))
                .color(theme::text_primary()),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (close_r, c_resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
            let c_resp = c_resp.on_hover_cursor(CursorIcon::PointingHand);
            if c_resp.hovered() {
                ui.painter()
                    .rect_filled(close_r, CornerRadius::same(6), theme::shade(18));
            }
            icons::paint(
                ui.painter(),
                close_r.center(),
                regular::X,
                13.0,
                theme::text_muted(),
                IconStyle::Regular,
            );
            if c_resp.clicked() {
                action = MonitorPanelAction::Close;
            }

            let (ref_r, r_resp) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
            let r_resp = r_resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(&*t!("sftp_btn_refresh"));
            if r_resp.hovered() {
                ui.painter()
                    .rect_filled(ref_r, CornerRadius::same(6), theme::shade(18));
            }
            icons::paint(
                ui.painter(),
                ref_r.center(),
                regular::REFRESH,
                13.0,
                theme::accent(),
                IconStyle::Regular,
            );
            if r_resp.clicked() {
                action = MonitorPanelAction::Refresh;
            }
        });
    });

    child.add_space(8.0);

    // Sub-tabs
    child.horizontal(|ui| {
        let tabs = [
            (MonitorSubTab::Overview, &*t!("monitor_tab_overview")),
            (MonitorSubTab::Ops, "Docker / Services"),
            (MonitorSubTab::Processes, &*t!("monitor_tab_procs")),
        ];
        for (tab, label) in tabs {
            let active = state.tab == tab;
            let g = ui.painter().layout_no_wrap(
                label.to_owned(),
                theme::medium(11.5),
                theme::text_primary(),
            );
            let (r, resp) = ui.allocate_exact_size(vec2(g.size().x + 16.0, 24.0), Sense::click());
            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
            ui.painter().rect_filled(
                r,
                CornerRadius::same(12),
                if active {
                    theme::ACCENT_BLUE
                } else if resp.hovered() {
                    theme::shade(18)
                } else {
                    theme::shade(10)
                },
            );
            ui.painter().text(
                r.center(),
                Align2::CENTER_CENTER,
                label,
                theme::medium(11.5),
                if active {
                    Color32::WHITE
                } else {
                    theme::text_primary()
                },
            );
            if resp.clicked() {
                state.tab = tab;
            }
        }
    });

    child.add_space(10.0);

    if let Some(err) = &state.error {
        egui::Frame::NONE
            .fill(theme::danger_bg())
            .stroke(Stroke::new(1.0, theme::danger_border()))
            .corner_radius(CornerRadius::same(theme::RADIUS_SM))
            .inner_margin(Margin::same(8))
            .show(&mut child, |ui| {
                ui.label(
                    RichText::new(err)
                        .font(theme::regular(11.5))
                        .color(theme::danger_text()),
                );
            });
        child.add_space(8.0);
    }

    if let Some(msg) = &state.status_msg {
        child.label(
            RichText::new(msg)
                .font(theme::medium(11.5))
                .color(theme::ACCENT_GREEN),
        );
        child.add_space(6.0);
    }

    if state.loading && state.snapshot.is_none() {
        child.add_space(24.0);
        child.vertical_centered(|ui| {
            ui.spinner();
            ui.add_space(8.0);
            ui.label(
                RichText::new(&*t!("monitor_loading"))
                    .font(theme::regular(12.5))
                    .color(theme::text_muted()),
            );
        });
        return action;
    }

    let Some(snap) = state.snapshot.clone() else {
        return action;
    };

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(&mut child, |ui| match state.tab {
            MonitorSubTab::Overview => {
                egui::Frame::NONE
                    .fill(theme::card())
                    .stroke(Stroke::new(1.0, theme::shade(16)))
                    .corner_radius(CornerRadius::same(theme::RADIUS_MD))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(&snap.hostname)
                                .font(theme::semibold(13.5))
                                .color(theme::text_primary()),
                        );
                        if !snap.kernel.is_empty() {
                            ui.label(
                                RichText::new(&snap.kernel)
                                    .font(theme::regular(11.5))
                                    .color(theme::text_muted()),
                            );
                        }
                        if !snap.uptime.is_empty() {
                            ui.label(
                                RichText::new(&snap.uptime)
                                    .font(theme::regular(11.5))
                                    .color(theme::ACCENT_GREEN),
                            );
                        }
                    });
                ui.add_space(10.0);

                let cpu_frac = (snap.load_1 / snap.cpu_cores.max(1) as f32).clamp(0.0, 1.0);
                progress_bar(
                    ui,
                    &format!("CPU ({} cores)", snap.cpu_cores),
                    &format!(
                        "load {:.2} / {:.2} / {:.2}",
                        snap.load_1, snap.load_5, snap.load_15
                    ),
                    cpu_frac,
                    if cpu_frac > 0.85 {
                        theme::DANGER
                    } else {
                        theme::ACCENT_BLUE
                    },
                );

                if snap.mem_total_bytes > 0 {
                    let mem_frac = snap.mem_used_bytes as f32 / snap.mem_total_bytes as f32;
                    progress_bar(
                        ui,
                        "RAM",
                        &format!(
                            "{} / {} ({:.0}%)",
                            format_size(Some(snap.mem_used_bytes), false),
                            format_size(Some(snap.mem_total_bytes), false),
                            mem_frac * 100.0
                        ),
                        mem_frac,
                        if mem_frac > 0.85 {
                            theme::DANGER
                        } else {
                            theme::ACCENT_GREEN
                        },
                    );
                }

                for d in &snap.disks {
                    progress_bar(
                        ui,
                        &format!("Disk {}", d.mount),
                        &format!(
                            "{} / {} ({:.0}%)",
                            format_size(Some(d.used_bytes), false),
                            format_size(Some(d.total_bytes), false),
                            d.percent
                        ),
                        d.percent / 100.0,
                        if d.percent > 85.0 {
                            theme::DANGER
                        } else {
                            theme::ACCENT_ORANGE
                        },
                    );
                }

                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "Network  ↓ {}   ↑ {}",
                        format_size(Some(snap.net_rx_bytes), false),
                        format_size(Some(snap.net_tx_bytes), false)
                    ))
                    .font(theme::medium(11.5))
                    .color(theme::text_muted()),
                );
            }
            MonitorSubTab::Ops => {
                ui.label(
                    RichText::new(format!("Docker ({})", snap.containers.len()))
                        .font(theme::semibold(12.5))
                        .color(theme::text_primary()),
                );
                ui.add_space(6.0);
                if snap.containers.is_empty() {
                    ui.label(
                        RichText::new(&*t!("monitor_no_docker"))
                            .font(theme::regular(11.5))
                            .color(theme::text_muted()),
                    );
                } else {
                    for c in &snap.containers {
                        egui::Frame::NONE
                            .fill(theme::card())
                            .stroke(Stroke::new(1.0, theme::shade(16)))
                            .corner_radius(CornerRadius::same(theme::RADIUS_SM))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (dot_r, _) =
                                        ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                                    ui.painter().circle_filled(
                                        dot_r.center(),
                                        4.0,
                                        if c.running {
                                            theme::ACCENT_GREEN
                                        } else {
                                            theme::text_disabled()
                                        },
                                    );
                                    ui.label(
                                        RichText::new(&c.name)
                                            .font(theme::semibold(12.0))
                                            .color(theme::text_primary()),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("↻").clicked() {
                                                action = MonitorPanelAction::DockerAction {
                                                    id: c.id.clone(),
                                                    action: OpsAction::Restart,
                                                };
                                            }
                                            if c.running {
                                                if ui.small_button("■").clicked() {
                                                    action = MonitorPanelAction::DockerAction {
                                                        id: c.id.clone(),
                                                        action: OpsAction::Stop,
                                                    };
                                                }
                                            } else if ui.small_button("▶").clicked() {
                                                action = MonitorPanelAction::DockerAction {
                                                    id: c.id.clone(),
                                                    action: OpsAction::Start,
                                                };
                                            }
                                        },
                                    );
                                });
                                ui.label(
                                    RichText::new(format!("{} · {}", c.image, c.status))
                                        .font(theme::regular(11.0))
                                        .color(theme::text_muted()),
                                );
                            });
                        ui.add_space(4.0);
                    }
                }

                ui.add_space(10.0);
                ui.label(
                    RichText::new(format!("Systemd ({})", snap.services.len()))
                        .font(theme::semibold(12.5))
                        .color(theme::text_primary()),
                );
                ui.add_space(6.0);
                for svc in &snap.services {
                    ui.horizontal(|ui| {
                        let ok = svc.active_state == "active";
                        let color = if ok {
                            theme::ACCENT_GREEN
                        } else {
                            theme::DANGER
                        };
                        let (pill, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                        ui.painter().rect(
                            pill,
                            CornerRadius::same(4),
                            color,
                            Stroke::NONE,
                            StrokeKind::Inside,
                        );
                        ui.label(
                            RichText::new(&svc.name)
                                .font(theme::medium(11.5))
                                .color(theme::text_primary()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("↻").clicked() {
                                action = MonitorPanelAction::ServiceAction {
                                    unit: svc.name.clone(),
                                    action: OpsAction::Restart,
                                };
                            }
                        });
                    });
                    ui.add_space(2.0);
                }
            }
            MonitorSubTab::Processes => {
                ui.label(
                    RichText::new(&*t!("monitor_top_procs"))
                        .font(theme::semibold(12.5))
                        .color(theme::text_primary()),
                );
                ui.add_space(4.0);
                for proc in &snap.processes {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{:>5}%", proc.cpu))
                                .font(egui::FontId::monospace(11.0))
                                .color(theme::ACCENT_BLUE),
                        );
                        ui.label(
                            RichText::new(format!("{:>4}%", proc.mem))
                                .font(egui::FontId::monospace(11.0))
                                .color(theme::ACCENT_GREEN),
                        );
                        ui.label(
                            RichText::new(&proc.command)
                                .font(theme::regular(11.5))
                                .color(theme::text_primary()),
                        );
                    });
                }

                ui.add_space(12.0);
                ui.label(
                    RichText::new(&*t!("monitor_open_ports"))
                        .font(theme::semibold(12.5))
                        .color(theme::text_primary()),
                );
                ui.add_space(4.0);
                for port in &snap.ports {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&port.proto)
                                .font(egui::FontId::monospace(11.0))
                                .color(theme::ACCENT_ORANGE),
                        );
                        ui.label(
                            RichText::new(&port.address)
                                .font(egui::FontId::monospace(11.0))
                                .color(theme::text_primary()),
                        );
                    });
                }
            }
        });

    action
}
