//! Activity and connection logs view (SSH, SFTP, Sync).

use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme;
use chrono::{DateTime, Local};
use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Margin, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, pos2, vec2,
};
use rust_i18n::t;

const MAX_LOG_ENTRIES: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogCategory {
    Ssh,
    Local,
    Sftp,
    #[allow(dead_code)]
    Sync,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Info,
    Success,
    Error,
}

#[derive(Debug, Clone)]
pub struct LogEntry {
    pub timestamp: DateTime<Local>,
    pub category: LogCategory,
    pub level: LogLevel,
    pub target: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogFilter {
    #[default]
    All,
    Ssh,
    Sftp,
    Errors,
}

#[derive(Default)]
pub struct LogsState {
    pub entries: Vec<LogEntry>,
    pub query: String,
    pub filter: LogFilter,
}

impl LogsState {
    pub fn push(
        &mut self,
        category: LogCategory,
        level: LogLevel,
        target: impl Into<String>,
        message: impl Into<String>,
    ) {
        self.entries.push(LogEntry {
            timestamp: Local::now(),
            category,
            level,
            target: target.into(),
            message: message.into(),
        });
        if self.entries.len() > MAX_LOG_ENTRIES {
            let overflow = self.entries.len() - MAX_LOG_ENTRIES;
            self.entries.drain(0..overflow);
        }
    }

    pub fn format_all(&self) -> String {
        self.entries
            .iter()
            .rev()
            .map(|e| {
                let cat = match e.category {
                    LogCategory::Ssh => "SSH",
                    LogCategory::Local => "LOCAL",
                    LogCategory::Sftp => "SFTP",
                    LogCategory::Sync => "SYNC",
                };
                let lvl = match e.level {
                    LogLevel::Info => "INFO",
                    LogLevel::Success => "OK",
                    LogLevel::Error => "ERR",
                };
                format!(
                    "[{}] [{}|{}] {}: {}",
                    e.timestamp.format("%H:%M:%S"),
                    cat,
                    lvl,
                    e.target,
                    e.message
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

pub enum LogsAction {
    None,
    CopyAll,
}

pub fn render_logs_view(ui: &mut Ui, state: &mut LogsState) -> LogsAction {
    let mut action = LogsAction::None;
    let area = ui.max_rect();
    let inner = area.shrink2(vec2(20.0, 14.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));

    // Top bar: title + search + filter pills + copy/clear
    child.horizontal(|ui| {
        ui.label(
            RichText::new(&*t!("nav_logs"))
                .font(theme::semibold(18.0))
                .color(theme::text_primary()),
        );
        ui.add_space(12.0);

        let filters = [
            (LogFilter::All, &*t!("logs_filter_all")),
            (LogFilter::Ssh, "SSH"),
            (LogFilter::Sftp, "SFTP"),
            (LogFilter::Errors, &*t!("logs_filter_errors")),
        ];
        for (f, label) in filters {
            let active = state.filter == f;
            let (rect, resp) = ui.allocate_exact_size(vec2(64.0, 26.0), Sense::click());
            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
            let bg = if active {
                theme::ACCENT_BLUE
            } else if resp.hovered() {
                theme::shade(18)
            } else {
                theme::shade(10)
            };
            ui.painter().rect_filled(rect, CornerRadius::same(13), bg);
            ui.painter().text(
                rect.center(),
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
                state.filter = f;
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if !state.entries.is_empty() {
                if ui.small_button(&*t!("logs_clear")).clicked() {
                    state.entries.clear();
                }
                if ui.small_button(&*t!("logs_copy")).clicked() {
                    action = LogsAction::CopyAll;
                }
            }
            ui.add_sized(
                vec2(190.0, 26.0),
                egui::TextEdit::singleline(&mut state.query)
                    .hint_text(&*t!("logs_search_hint"))
                    .font(theme::regular(12.5)),
            );
        });
    });

    child.add_space(12.0);

    let q = state.query.trim().to_ascii_lowercase();
    let visible: Vec<&LogEntry> = state
        .entries
        .iter()
        .rev()
        .filter(|e| match state.filter {
            LogFilter::All => true,
            LogFilter::Ssh => e.category == LogCategory::Ssh,
            LogFilter::Sftp => e.category == LogCategory::Sftp,
            LogFilter::Errors => e.level == LogLevel::Error,
        })
        .filter(|e| {
            q.is_empty()
                || e.target.to_ascii_lowercase().contains(&q)
                || e.message.to_ascii_lowercase().contains(&q)
        })
        .collect();

    if visible.is_empty() {
        let avail = child.available_rect_before_wrap();
        let p = child.painter();
        let cx = avail.center().x;
        let cy = avail.center().y - 24.0;
        let tile = Rect::from_center_size(pos2(cx, cy), vec2(48.0, 48.0));
        p.rect_filled(tile, CornerRadius::same(12), theme::shade(14));
        icons::paint(
            p,
            tile.center(),
            regular::CLOCK,
            22.0,
            theme::text_muted(),
            IconStyle::Regular,
        );
        p.text(
            pos2(cx, cy + 42.0),
            Align2::CENTER_CENTER,
            &*t!("logs_empty_title"),
            theme::semibold(15.0),
            theme::text_primary(),
        );
        p.text(
            pos2(cx, cy + 66.0),
            Align2::CENTER_CENTER,
            &*t!("logs_empty_desc"),
            theme::regular(12.5),
            theme::text_muted(),
        );
        return action;
    }

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            for entry in visible {
                let (badge_label, badge_color) = match (entry.category, entry.level) {
                    (_, LogLevel::Error) => ("ERR", theme::DANGER),
                    (LogCategory::Ssh, LogLevel::Success) => ("SSH", theme::ACCENT_GREEN),
                    (LogCategory::Ssh, _) => ("SSH", theme::ACCENT_BLUE),
                    (LogCategory::Local, LogLevel::Success) => ("LOCAL", theme::ACCENT_GREEN),
                    (LogCategory::Local, _) => ("LOCAL", theme::ACCENT_BLUE),
                    (LogCategory::Sftp, LogLevel::Success) => ("SFTP", theme::ACCENT_GREEN),
                    (LogCategory::Sftp, _) => ("SFTP", theme::ACCENT_ORANGE),
                    (LogCategory::Sync, _) => ("SYNC", theme::accent()),
                };

                egui::Frame::NONE
                    .fill(theme::card())
                    .stroke(Stroke::new(
                        1.0,
                        if theme::is_dark() {
                            Color32::from_white_alpha(14)
                        } else {
                            theme::shade(12)
                        },
                    ))
                    .corner_radius(CornerRadius::same(theme::RADIUS_MD))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(entry.timestamp.format("%H:%M:%S").to_string())
                                    .font(egui::FontId::monospace(11.5))
                                    .color(theme::text_muted()),
                            );
                            let (pill, _) =
                                ui.allocate_exact_size(vec2(44.0, 18.0), Sense::hover());
                            ui.painter().rect(
                                pill,
                                CornerRadius::same(9),
                                badge_color.gamma_multiply(0.18),
                                Stroke::new(1.0, badge_color.gamma_multiply(0.45)),
                                StrokeKind::Inside,
                            );
                            ui.painter().text(
                                pill.center(),
                                Align2::CENTER_CENTER,
                                badge_label,
                                theme::semibold(10.0),
                                badge_color,
                            );
                            ui.label(
                                RichText::new(&entry.target)
                                    .font(theme::semibold(12.5))
                                    .color(theme::text_primary()),
                            );
                            ui.label(
                                RichText::new(&entry.message)
                                    .font(theme::regular(12.5))
                                    .color(if entry.level == LogLevel::Error {
                                        theme::danger()
                                    } else {
                                        theme::text_muted()
                                    }),
                            );
                        });
                    });
                ui.add_space(6.0);
            }
        });

    action
}
