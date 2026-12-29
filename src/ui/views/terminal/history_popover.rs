//! Floating command history popover anchored above the terminal session bar,
//! plus a lightweight keystroke tracker that records submitted commands.

use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::{
    Align2, Area, Color32, CornerRadius, CursorIcon, Frame, Id, Key, Margin, Order, Rect, RichText,
    Sense, Stroke, StrokeKind, pos2, vec2,
};
use rust_i18n::t;
use uuid::Uuid;

/// Tracks keystrokes typed into a terminal pane and yields complete command lines on Enter.
#[derive(Default, Debug, Clone)]
pub struct CommandLineTracker {
    buf: String,
    poisoned: bool,
}

impl CommandLineTracker {
    pub fn on_text(&mut self, text: &str) {
        if self.poisoned {
            return;
        }
        for ch in text.chars() {
            if ch == '\r' || ch == '\n' {
                continue;
            }
            if !ch.is_control() && self.buf.len() < 2048 {
                self.buf.push(ch);
            }
        }
    }

    pub fn on_paste(&mut self, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        for (idx, part) in text.split('\n').enumerate() {
            let line = part.trim_end_matches('\r');
            if idx > 0
                && let Some(cmd) = self.take_submitted()
            {
                out.push(cmd);
            }
            self.on_text(line);
        }
        out
    }

    pub fn on_backspace(&mut self) {
        if !self.poisoned {
            self.buf.pop();
        }
    }

    pub fn on_cancel(&mut self) {
        self.buf.clear();
        self.poisoned = false;
    }

    /// Navigation keys (arrows, tab completion, etc.) can rewrite the remote shell line;
    /// mark current line poisoned so we never record garbled partial text.
    pub fn on_line_edit_escape(&mut self) {
        self.buf.clear();
        self.poisoned = true;
    }

    pub fn take_submitted(&mut self) -> Option<String> {
        let was_poisoned = self.poisoned;
        self.poisoned = false;
        let line = std::mem::take(&mut self.buf);
        if was_poisoned || line.is_empty() {
            None
        } else {
            Some(line)
        }
    }
}

pub enum TermHistoryAction {
    None,
    Insert(String),
    Run(String),
    SaveAsSnippet(String),
    Delete(String),
    ClearAll,
    Close,
}

#[derive(Default)]
pub struct TermHistoryState {
    pub open_for: Option<Uuid>,
    pub query: String,
    pub selected: usize,
    pub just_opened: bool,
}

impl TermHistoryState {
    pub fn toggle(&mut self, tab_id: Uuid) {
        if self.open_for == Some(tab_id) {
            self.open_for = None;
        } else {
            self.open_for = Some(tab_id);
            self.query.clear();
            self.selected = 0;
            self.just_opened = true;
        }
    }

    pub fn close(&mut self) {
        self.open_for = None;
    }
}

pub fn render_terminal_history_popover(
    ctx: &egui::Context,
    tab_id: Uuid,
    term_rect: Rect,
    history: &[String],
    state: &mut TermHistoryState,
) -> TermHistoryAction {
    let mut action = TermHistoryAction::None;

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        return TermHistoryAction::Close;
    }

    let q = state.query.trim().to_ascii_lowercase();
    let matched: Vec<&String> = history
        .iter()
        .filter(|cmd| q.is_empty() || cmd.to_ascii_lowercase().contains(&q))
        .collect();

    if matched.is_empty() {
        state.selected = 0;
    } else if state.selected >= matched.len() {
        state.selected = matched.len() - 1;
    }

    let (up, down, enter, shift) = ctx.input(|i| {
        (
            i.key_pressed(Key::ArrowUp),
            i.key_pressed(Key::ArrowDown),
            i.key_pressed(Key::Enter),
            i.modifiers.shift,
        )
    });
    if !matched.is_empty() {
        if up {
            state.selected = if state.selected == 0 {
                matched.len() - 1
            } else {
                state.selected - 1
            };
        } else if down {
            state.selected = (state.selected + 1) % matched.len();
        } else if enter {
            let cmd = matched[state.selected].clone();
            return if shift {
                TermHistoryAction::Run(cmd)
            } else {
                TermHistoryAction::Insert(cmd)
            };
        }
    }

    let w = 420.0_f32.min((term_rect.width() - 16.0).max(240.0));
    let max_h = 340.0_f32.min((term_rect.height() - 16.0).max(160.0));
    let anchor = pos2(
        term_rect.right() - w - 10.0,
        term_rect.bottom() - max_h - 6.0,
    );

    let area_resp = Area::new(Id::unique(("term_history_popover", tab_id)))
        .order(Order::Foreground)
        .fixed_pos(anchor)
        .show(ctx, |ui| {
            Frame::NONE
                .fill(theme::DARK_SURFACE)
                .stroke(Stroke::new(1.0, theme::DARK_BORDER_STRONG))
                .corner_radius(CornerRadius::same(theme::RADIUS_LG))
                .inner_margin(Margin::same(10))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 8],
                    blur: 24,
                    spread: 0,
                    color: Color32::from_black_alpha(120),
                })
                .show(ui, |ui| {
                    ui.set_width(w - 20.0);
                    ui.set_max_height(max_h - 20.0);

                    let search_resp = ui.add(
                        egui::TextEdit::singleline(&mut state.query)
                            .id_salt(("term_hist_search", tab_id))
                            .desired_width(f32::INFINITY)
                            .hint_text(
                                RichText::new(&*t!("term_hist_search"))
                                    .color(theme::DARK_MUTED)
                                    .font(theme::regular(12.5)),
                            )
                            .font(theme::regular(12.5))
                            .text_color(theme::TOPBAR_TEXT),
                    );
                    if state.just_opened {
                        search_resp.request_focus();
                        state.just_opened = false;
                    }

                    ui.add_space(8.0);

                    let list_h = (max_h - 106.0).max(64.0);
                    egui::ScrollArea::vertical()
                        .id_salt(("term_hist_scroll", tab_id))
                        .max_height(list_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if matched.is_empty() {
                                ui.add_space(18.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new(&*t!("term_hist_empty"))
                                            .font(theme::medium(12.5))
                                            .color(theme::DARK_MUTED),
                                    );
                                });
                            } else {
                                for (idx, cmd) in matched.iter().enumerate() {
                                    let row_w = ui.available_width();
                                    let (rect, _) =
                                        ui.allocate_exact_size(vec2(row_w, 32.0), Sense::hover());
                                    let is_sel = idx == state.selected;

                                    let del_r = Rect::from_center_size(
                                        pos2(rect.right() - 14.0, rect.center().y),
                                        vec2(22.0, 22.0),
                                    );
                                    let save_r = Rect::from_center_size(
                                        pos2(del_r.left() - 14.0, rect.center().y),
                                        vec2(22.0, 22.0),
                                    );
                                    let run_r = Rect::from_center_size(
                                        pos2(save_r.left() - 14.0, rect.center().y),
                                        vec2(22.0, 22.0),
                                    );
                                    let main_r = Rect::from_min_max(
                                        rect.min,
                                        pos2(run_r.left() - 4.0, rect.bottom()),
                                    );

                                    let main_resp = ui
                                        .interact(
                                            main_r,
                                            Id::unique(("term_hist_row", tab_id, idx)),
                                            Sense::click(),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    let run_resp = ui
                                        .interact(
                                            run_r,
                                            Id::unique(("term_hist_run", tab_id, idx)),
                                            Sense::click(),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(&*t!("snip_run"));
                                    let save_resp = ui
                                        .interact(
                                            save_r,
                                            Id::unique(("term_hist_save", tab_id, idx)),
                                            Sense::click(),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(&*t!("term_hist_save_snippet"));
                                    let del_resp = ui
                                        .interact(
                                            del_r,
                                            Id::unique(("term_hist_del", tab_id, idx)),
                                            Sense::click(),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand);

                                    let p = ui.painter();
                                    let row_hovered = main_resp.hovered()
                                        || run_resp.hovered()
                                        || save_resp.hovered()
                                        || del_resp.hovered();
                                    if is_sel || row_hovered {
                                        p.rect_filled(
                                            rect,
                                            CornerRadius::same(theme::RADIUS_SM),
                                            if is_sel {
                                                theme::accent().gamma_multiply(0.22)
                                            } else {
                                                theme::DARK_SURFACE_HOVER
                                            },
                                        );
                                    }

                                    let max_tx = (main_r.width() - 14.0).max(40.0);
                                    let mut job = egui::text::LayoutJob::simple_singleline(
                                        (*cmd).clone(),
                                        egui::FontId::monospace(11.5),
                                        theme::TOPBAR_TEXT,
                                    );
                                    job.wrap = egui::text::TextWrapping::truncate_at_width(max_tx);
                                    let g = p.layout_job(job);
                                    p.galley(
                                        pos2(
                                            main_r.left() + 8.0,
                                            main_r.center().y - g.size().y * 0.5,
                                        ),
                                        g,
                                        theme::TOPBAR_TEXT,
                                    );

                                    if run_resp.hovered() {
                                        p.rect_filled(
                                            run_r,
                                            CornerRadius::same(5),
                                            theme::shade(22),
                                        );
                                    }
                                    icons::paint(
                                        p,
                                        run_r.center(),
                                        regular::ARROW_LINE_RIGHT,
                                        12.0,
                                        if run_resp.hovered() {
                                            theme::ACCENT_GREEN
                                        } else {
                                            theme::DARK_MUTED
                                        },
                                        IconStyle::Regular,
                                    );

                                    if save_resp.hovered() {
                                        p.rect_filled(
                                            save_r,
                                            CornerRadius::same(5),
                                            theme::shade(22),
                                        );
                                    }
                                    icons::paint(
                                        p,
                                        save_r.center(),
                                        regular::PLUS,
                                        12.0,
                                        if save_resp.hovered() {
                                            theme::accent()
                                        } else {
                                            theme::DARK_MUTED
                                        },
                                        IconStyle::Regular,
                                    );

                                    if del_resp.hovered() {
                                        p.rect_filled(
                                            del_r,
                                            CornerRadius::same(5),
                                            theme::shade(22),
                                        );
                                    }
                                    icons::paint(
                                        p,
                                        del_r.center(),
                                        regular::X,
                                        11.0,
                                        if del_resp.hovered() {
                                            theme::danger()
                                        } else {
                                            theme::DARK_MUTED
                                        },
                                        IconStyle::Regular,
                                    );

                                    if main_resp.clicked() {
                                        action = TermHistoryAction::Insert((*cmd).clone());
                                    } else if run_resp.clicked() {
                                        action = TermHistoryAction::Run((*cmd).clone());
                                    } else if save_resp.clicked() {
                                        action = TermHistoryAction::SaveAsSnippet((*cmd).clone());
                                    } else if del_resp.clicked() {
                                        action = TermHistoryAction::Delete((*cmd).clone());
                                    }
                                }
                            }
                        });

                    ui.add_space(6.0);
                    let (foot_rect, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                    let p = ui.painter();
                    p.hline(
                        foot_rect.x_range(),
                        foot_rect.top(),
                        Stroke::new(1.0, theme::DARK_BORDER_STRONG),
                    );
                    p.text(
                        pos2(foot_rect.left() + 4.0, foot_rect.center().y + 2.0),
                        Align2::LEFT_CENTER,
                        &*t!("term_hist_hint"),
                        theme::regular(11.0),
                        theme::DARK_MUTED,
                    );
                    if !history.is_empty() {
                        let clear_w = 72.0;
                        let clear_r = Rect::from_min_size(
                            pos2(foot_rect.right() - clear_w, foot_rect.top() + 3.0),
                            vec2(clear_w, 20.0),
                        );
                        let c_resp = ui
                            .interact(
                                clear_r,
                                Id::unique(("term_hist_clear", tab_id)),
                                Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if c_resp.hovered() {
                            p.rect_stroke(
                                clear_r,
                                CornerRadius::same(4),
                                Stroke::new(1.0, theme::danger().gamma_multiply(0.5)),
                                StrokeKind::Inside,
                            );
                        }
                        p.text(
                            clear_r.center(),
                            Align2::CENTER_CENTER,
                            &*t!("term_hist_clear"),
                            theme::medium(11.0),
                            if c_resp.hovered() {
                                theme::danger()
                            } else {
                                theme::DARK_MUTED
                            },
                        );
                        if c_resp.clicked() {
                            action = TermHistoryAction::ClearAll;
                        }
                    }
                });
        });

    if matches!(action, TermHistoryAction::None) && area_resp.response.clicked_elsewhere() {
        return TermHistoryAction::Close;
    }

    action
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracker_records_typed_and_pasted_commands_and_skips_cancelled() {
        let mut tr = CommandLineTracker::default();
        tr.on_text("docker ps");
        tr.on_backspace();
        tr.on_text("s -a");
        assert_eq!(tr.take_submitted().as_deref(), Some("docker ps -a"));

        tr.on_text("rm -rf /oops");
        tr.on_cancel();
        assert_eq!(tr.take_submitted(), None);

        tr.on_text("git st");
        tr.on_line_edit_escape();
        assert_eq!(tr.take_submitted(), None);

        let pasted = tr.on_paste("ls -la\nwhoami");
        assert_eq!(pasted, vec!["ls -la".to_string()]);
        assert_eq!(tr.take_submitted().as_deref(), Some("whoami"));
    }
}
