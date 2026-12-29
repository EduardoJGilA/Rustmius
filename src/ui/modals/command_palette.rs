//! Global Quick Command Palette (`Ctrl+K` / `Cmd+K`) to jump to hosts, snippets, tunnels, or views.

use crate::storage::{Host, Vault};
use crate::ui::layout::sidebar::NavSection;
use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::{
    Align2, Area, Color32, CornerRadius, CursorIcon, Frame, Id, Key, Margin, Order, RichText,
    Sense, Stroke, pos2, vec2,
};
use rust_i18n::t;
use uuid::Uuid;

#[derive(Default)]
pub struct CommandPaletteState {
    pub open: bool,
    pub query: String,
    pub selected: usize,
    pub just_opened: bool,
}

impl CommandPaletteState {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.query.clear();
            self.selected = 0;
            self.just_opened = true;
        }
    }
}

pub enum PaletteAction {
    None,
    ConnectHost(Host),
    OpenHostSftp(Host),
    InsertSnippet(Uuid),
    InsertHistory(String),
    ToggleForward(Uuid),
    Navigate(NavSection),
    OpenSftp,
    OpenLocalTerminal,
    OpenSettings,
}

enum EntryKind {
    Host(Box<Host>),
    Snippet(Uuid),
    History(String),
    Forward(Uuid),
    Nav(NavSection),
    Sftp,
    LocalTerminal,
    Settings,
}

struct PaletteEntry {
    glyph: &'static str,
    badge: &'static str,
    badge_color: Color32,
    title: String,
    subtitle: String,
    kind: EntryKind,
}

pub fn render_command_palette(
    ctx: &egui::Context,
    state: &mut CommandPaletteState,
    vault: &Vault,
    has_active_session: bool,
) -> PaletteAction {
    if !state.open {
        return PaletteAction::None;
    }

    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        state.open = false;
        return PaletteAction::None;
    }

    let q = state.query.trim().to_ascii_lowercase();
    let mut entries: Vec<PaletteEntry> = Vec::new();

    for host in &vault.hosts {
        let group = vault.group_name(host.group_id).unwrap_or("");
        let addr = if host.port == 22 {
            format!("{}@{}", host.username, host.hostname)
        } else {
            format!("{}@{}:{}", host.username, host.hostname, host.port)
        };
        if q.is_empty()
            || host.label.to_ascii_lowercase().contains(&q)
            || addr.to_ascii_lowercase().contains(&q)
            || group.to_ascii_lowercase().contains(&q)
        {
            let subtitle = if group.is_empty() {
                addr
            } else {
                format!("{addr}  ·  {group}")
            };
            entries.push(PaletteEntry {
                glyph: regular::TERMINAL_WINDOW,
                badge: "SSH",
                badge_color: theme::ACCENT_GREEN,
                title: host.label.clone(),
                subtitle,
                kind: EntryKind::Host(Box::new(host.clone())),
            });
        }
    }

    if has_active_session {
        for snip in &vault.snippets {
            if q.is_empty() || snip.matches(&q) {
                entries.push(PaletteEntry {
                    glyph: regular::BRACKETS_CURLY,
                    badge: "SNIP",
                    badge_color: theme::ACCENT_BLUE,
                    title: if snip.label.trim().is_empty() {
                        snip.command.lines().next().unwrap_or("").to_owned()
                    } else {
                        snip.label.clone()
                    },
                    subtitle: snip.command.replace('\n', " ↵ "),
                    kind: EntryKind::Snippet(snip.id),
                });
            }
        }
        let mut hist_added = 0usize;
        for cmd in &vault.command_history {
            if q.is_empty() || cmd.to_ascii_lowercase().contains(&q) {
                entries.push(PaletteEntry {
                    glyph: regular::CLOCK,
                    badge: "HIST",
                    badge_color: theme::DARK_ACCENT,
                    title: cmd.clone(),
                    subtitle: t!("term_bar_history").into_owned(),
                    kind: EntryKind::History(cmd.clone()),
                });
                hist_added += 1;
                if hist_added >= 15 {
                    break;
                }
            }
        }
    }

    for fwd in &vault.forwards {
        let summary = fwd.summary();
        if q.is_empty()
            || fwd.label.to_ascii_lowercase().contains(&q)
            || summary.to_ascii_lowercase().contains(&q)
        {
            entries.push(PaletteEntry {
                glyph: regular::SHARE_FAT,
                badge: "TUN",
                badge_color: theme::ACCENT_ORANGE,
                title: fwd.label.clone(),
                subtitle: summary,
                kind: EntryKind::Forward(fwd.id),
            });
        }
    }

    let navs = [
        (
            regular::TERMINAL_WINDOW,
            t!("local_terminal").into_owned(),
            EntryKind::LocalTerminal,
        ),
        (
            regular::HARD_DRIVES,
            t!("nav_hosts").into_owned(),
            EntryKind::Nav(NavSection::Hosts),
        ),
        (
            regular::FOLDER_SIMPLE,
            t!("tab_sftp").into_owned(),
            EntryKind::Sftp,
        ),
        (
            regular::KEY,
            t!("nav_keychain").into_owned(),
            EntryKind::Nav(NavSection::Keychain),
        ),
        (
            regular::SHARE_FAT,
            t!("nav_port_forwarding").into_owned(),
            EntryKind::Nav(NavSection::PortForwarding),
        ),
        (
            regular::BRACKETS_CURLY,
            t!("nav_snippets").into_owned(),
            EntryKind::Nav(NavSection::Snippets),
        ),
        (
            regular::CLOCK,
            t!("nav_logs").into_owned(),
            EntryKind::Nav(NavSection::Logs),
        ),
        (
            regular::GEAR,
            t!("menu_settings").into_owned(),
            EntryKind::Settings,
        ),
    ];
    for (glyph, title, kind) in navs {
        if q.is_empty() || title.to_ascii_lowercase().contains(&q) {
            entries.push(PaletteEntry {
                glyph,
                badge: "GO",
                badge_color: theme::DARK_MUTED,
                title,
                subtitle: String::new(),
                kind,
            });
        }
    }

    if entries.is_empty() {
        state.selected = 0;
    } else if state.selected >= entries.len() {
        state.selected = entries.len() - 1;
    }

    let mut trigger_selected = false;
    let mut trigger_sftp = false;
    ctx.input(|i| {
        if i.key_pressed(Key::ArrowDown) && !entries.is_empty() {
            state.selected = (state.selected + 1) % entries.len();
        }
        if i.key_pressed(Key::ArrowUp) && !entries.is_empty() {
            state.selected = (state.selected + entries.len() - 1) % entries.len();
        }
        if i.key_pressed(Key::Enter) && !entries.is_empty() {
            if i.modifiers.shift {
                trigger_sftp = true;
            } else {
                trigger_selected = true;
            }
        }
    });

    let screen = ctx.content_rect();
    // Subtle backdrop scrim
    Area::new(Id::unique("cmd_palette_scrim"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(110));
            if resp.clicked() {
                state.open = false;
            }
        });

    let width = 540.0_f32.min((screen.width() - 40.0).max(300.0));
    let top_y = screen.top() + (screen.height() * 0.14).max(56.0);
    let mut action = PaletteAction::None;

    Area::new(Id::unique("cmd_palette_box"))
        .order(Order::Tooltip)
        .fixed_pos(pos2(screen.center().x - width * 0.5, top_y))
        .show(ctx, |ui| {
            Frame::NONE
                .fill(theme::DARK_SURFACE)
                .stroke(Stroke::new(1.0, theme::DARK_BORDER_STRONG))
                .corner_radius(CornerRadius::same(theme::RADIUS_MODAL))
                .inner_margin(Margin::same(12))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 14],
                    blur: 36,
                    spread: 0,
                    color: Color32::from_black_alpha(150),
                })
                .show(ui, |ui| {
                    ui.set_width(width - 24.0);

                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut state.query)
                            .id_salt("cmd_palette_input")
                            .desired_width(f32::INFINITY)
                            .font(theme::regular(14.0))
                            .text_color(theme::TOPBAR_TEXT)
                            .hint_text(
                                RichText::new(&*t!("palette_hint"))
                                    .color(theme::DARK_MUTED)
                                    .font(theme::regular(14.0)),
                            ),
                    );
                    if state.just_opened {
                        resp.request_focus();
                        state.just_opened = false;
                    }
                    if resp.changed() {
                        state.selected = 0;
                    }

                    ui.add_space(10.0);

                    let max_h = (screen.height() * 0.48).clamp(180.0, 380.0);
                    egui::ScrollArea::vertical()
                        .max_height(max_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if entries.is_empty() {
                                ui.add_space(20.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new(&*t!("palette_empty"))
                                            .font(theme::regular(13.0))
                                            .color(theme::DARK_MUTED),
                                    );
                                });
                            } else {
                                for (idx, entry) in entries.iter().enumerate() {
                                    let is_sel = idx == state.selected;
                                    let (row, r_resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 38.0),
                                        Sense::click(),
                                    );
                                    let r_resp = r_resp.on_hover_cursor(CursorIcon::PointingHand);
                                    let p = ui.painter();
                                    if is_sel || r_resp.hovered() {
                                        p.rect_filled(
                                            row,
                                            CornerRadius::same(theme::RADIUS_SM),
                                            if is_sel {
                                                theme::ACCENT_BLUE.gamma_multiply(0.28)
                                            } else {
                                                theme::DARK_SURFACE_HOVER
                                            },
                                        );
                                    }
                                    icons::paint(
                                        p,
                                        pos2(row.left() + 16.0, row.center().y),
                                        entry.glyph,
                                        15.0,
                                        entry.badge_color,
                                        IconStyle::Regular,
                                    );

                                    let pill = egui::Rect::from_center_size(
                                        pos2(row.right() - 26.0, row.center().y),
                                        vec2(38.0, 18.0),
                                    );
                                    p.rect_filled(
                                        pill,
                                        CornerRadius::same(9),
                                        entry.badge_color.gamma_multiply(0.18),
                                    );
                                    p.text(
                                        pill.center(),
                                        Align2::CENTER_CENTER,
                                        entry.badge,
                                        theme::semibold(9.5),
                                        entry.badge_color,
                                    );

                                    let max_w = (pill.left() - row.left() - 40.0).max(60.0);
                                    if entry.subtitle.is_empty() {
                                        let mut job = egui::text::LayoutJob::simple_singleline(
                                            entry.title.clone(),
                                            theme::medium(13.0),
                                            theme::TOPBAR_TEXT,
                                        );
                                        job.wrap =
                                            egui::text::TextWrapping::truncate_at_width(max_w);
                                        let g = p.layout_job(job);
                                        p.galley(
                                            pos2(
                                                row.left() + 34.0,
                                                row.center().y - g.size().y * 0.5,
                                            ),
                                            g,
                                            theme::TOPBAR_TEXT,
                                        );
                                    } else {
                                        let mut t_job = egui::text::LayoutJob::simple_singleline(
                                            entry.title.clone(),
                                            theme::semibold(12.5),
                                            theme::TOPBAR_TEXT,
                                        );
                                        t_job.wrap =
                                            egui::text::TextWrapping::truncate_at_width(max_w);
                                        let tg = p.layout_job(t_job);
                                        let mut s_job = egui::text::LayoutJob::simple_singleline(
                                            entry.subtitle.clone(),
                                            theme::regular(11.0),
                                            theme::DARK_MUTED,
                                        );
                                        s_job.wrap =
                                            egui::text::TextWrapping::truncate_at_width(max_w);
                                        let sg = p.layout_job(s_job);
                                        p.galley(
                                            pos2(row.left() + 34.0, row.top() + 4.0),
                                            tg,
                                            theme::TOPBAR_TEXT,
                                        );
                                        p.galley(
                                            pos2(row.left() + 34.0, row.top() + 20.0),
                                            sg,
                                            theme::DARK_MUTED,
                                        );
                                    }

                                    if r_resp.clicked() {
                                        state.selected = idx;
                                        trigger_selected = true;
                                    }
                                    ui.add_space(2.0);
                                }
                            }
                        });
                });
        });

    if (trigger_selected || trigger_sftp)
        && let Some(entry) = entries.into_iter().nth(state.selected)
    {
        state.open = false;
        action = match entry.kind {
            EntryKind::Host(h) if trigger_sftp => PaletteAction::OpenHostSftp(*h),
            EntryKind::Host(h) => PaletteAction::ConnectHost(*h),
            EntryKind::Snippet(id) => PaletteAction::InsertSnippet(id),
            EntryKind::History(cmd) => PaletteAction::InsertHistory(cmd),
            EntryKind::Forward(id) => PaletteAction::ToggleForward(id),
            EntryKind::Nav(nav) => PaletteAction::Navigate(nav),
            EntryKind::Sftp => PaletteAction::OpenSftp,
            EntryKind::LocalTerminal => PaletteAction::OpenLocalTerminal,
            EntryKind::Settings => PaletteAction::OpenSettings,
        };
    }

    action
}
