//! Context menu and Actions dropdown popovers for SFTP panels.

use super::state::{
    DeleteItem, PaneSide, PanelState, SftpDialog, SftpUiState, SftpViewAction, can_edit_text,
    can_preview, join_path, parse_perms_mode,
};
use crate::i18n::Language;
use crate::ui::media::icons::{self, IconStyle, regular};
use crate::ui::theme;
use egui::{Align2, CornerRadius, Id, Rect, Sense, Stroke, Ui, pos2, vec2};
use rust_i18n::t;

const ITEM_H: f32 = 34.0;
const MENU_W: f32 = 236.0;

fn paint_menu_card(p: &egui::Painter, rect: Rect) {
    p.rect_filled(rect, CornerRadius::same(10), theme::popover_bg());
    p.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0, theme::separator()),
        egui::StrokeKind::Inside,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_menu_item(
    ui: &mut Ui,
    rect: Rect,
    cur_y: &mut f32,
    id_ns: &str,
    id_suffix: &str,
    label: &str,
    enabled: bool,
    danger: bool,
) -> bool {
    let item_rect =
        Rect::from_min_size(pos2(rect.left() + 6.0, *cur_y), vec2(MENU_W - 12.0, ITEM_H));
    *cur_y += ITEM_H;
    let resp = ui.interact(
        item_rect,
        Id::unique((id_ns, id_suffix)),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter();
    if enabled && resp.hovered() {
        p.rect_filled(item_rect, CornerRadius::same(6), theme::shade(16));
    }
    let color = if !enabled {
        theme::text_disabled()
    } else if danger {
        theme::danger()
    } else {
        theme::text_primary()
    };
    let icon = match id_suffix {
        "open" => regular::FOLDER_SIMPLE,
        "open_with" => regular::ARROW_SQUARE_OUT,
        "copy" => regular::COPY,
        "quick_edit" | "rename" => regular::PENCIL_SIMPLE,
        "delete" => regular::TRASH,
        "refresh" => regular::REFRESH,
        "new_folder" => regular::PLUS,
        "hidden" => regular::EYE,
        "perms" => regular::LOCK,
        "select_all" => regular::CHECK,
        "close" => regular::X,
        _ => regular::FILE,
    };
    icons::paint(
        p,
        pos2(item_rect.left() + 18.0, item_rect.center().y),
        icon,
        14.0,
        color,
        IconStyle::Regular,
    );
    p.text(
        pos2(item_rect.left() + 34.0, item_rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::regular(13.0),
        color,
    );
    enabled
        && resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
}

pub(super) fn render_actions_menu(
    ctx: &egui::Context,
    ui_state: &mut SftpUiState,
    left_panel: &mut PanelState,
    left_browsable: bool,
    right_panel: &mut PanelState,
    right_browsable: bool,
    _lang: Language,
) -> Option<SftpViewAction> {
    let menu = ui_state.actions_menu.clone()?;
    let mut out = None;
    let mut close_menu = false;

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui_state.actions_menu = None;
        return None;
    }

    let other_browsable = match menu.side {
        PaneSide::Left => right_browsable,
        PaneSide::Right => left_browsable,
    };
    let panel = match menu.side {
        PaneSide::Left => left_panel,
        PaneSide::Right => right_panel,
    };
    let selected = panel.selected_entries();
    let single_entry = (selected.len() == 1).then(|| selected[0].clone());
    let has_sel = !selected.is_empty();
    let has_single = single_entry.is_some();
    let can_open = single_entry.as_ref().is_some_and(|e| e.is_dir);

    let menu_h = 12.0 * ITEM_H + 12.0;
    let screen = ctx.content_rect();
    let x = (menu.anchor.right() - MENU_W)
        .min(screen.right() - MENU_W - 8.0)
        .max(8.0);
    let y = (menu.anchor.bottom() + 4.0)
        .min(screen.bottom() - menu_h - 8.0)
        .max(8.0);
    let menu_rect = Rect::from_min_size(pos2(x, y), vec2(MENU_W, menu_h));

    let area_resp = egui::Area::new(Id::unique("sftp_actions_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(menu_rect.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(menu_rect.size(), Sense::hover());
            paint_menu_card(ui.painter(), rect);
            let mut y = rect.top() + 6.0;

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "open",
                &t!("sftp_ctx_open"),
                can_open,
                false,
            ) && let Some(entry) = &single_entry
            {
                let next = join_path(&panel.path, &entry.name);
                panel.navigate(next.clone());
                out = Some(SftpViewAction::Navigate {
                    side: menu.side,
                    path: next,
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "preview",
                &t!("sftp_ctx_preview"),
                single_entry.as_ref().is_some_and(can_preview),
                false,
            ) && let Some(entry) = single_entry.clone()
            {
                out = Some(SftpViewAction::Preview {
                    side: menu.side,
                    entry,
                });
                close_menu = true;
            }

            let can_open_with = single_entry.as_ref().is_some_and(|e| !e.is_dir);
            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "open_with",
                &t!("sftp_ctx_open_with"),
                can_open_with,
                false,
            ) && let Some(entry) = single_entry.clone()
            {
                out = Some(SftpViewAction::OpenWith {
                    side: menu.side,
                    entry,
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "copy",
                &t!("sftp_ctx_copy_to_target"),
                has_sel && other_browsable,
                false,
            ) {
                out = Some(SftpViewAction::CopyToTarget {
                    from: menu.side,
                    entries: selected.clone(),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "rename",
                &t!("sftp_ctx_rename"),
                has_single,
                false,
            ) && let Some(entry) = &single_entry
            {
                ui_state.dialog = Some(SftpDialog::Rename {
                    side: menu.side,
                    old_path: join_path(&panel.path, &entry.name),
                    new_name: entry.name.clone(),
                });
                close_menu = true;
            }

            let act_delete_label = if selected.len() > 1 {
                format!("{} ({})", &*t!("sftp_ctx_delete"), selected.len())
            } else {
                t!("sftp_ctx_delete").to_string()
            };
            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "delete",
                &act_delete_label,
                has_sel,
                true,
            ) {
                ui_state.dialog = Some(SftpDialog::DeleteConfirm {
                    side: menu.side,
                    items: selected
                        .iter()
                        .map(|entry| DeleteItem {
                            path: join_path(&panel.path, &entry.name),
                            name: entry.name.clone(),
                            is_dir: entry.is_dir,
                        })
                        .collect(),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "refresh",
                &t!("sftp_ctx_refresh"),
                true,
                false,
            ) {
                out = Some(SftpViewAction::Refresh(menu.side));
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "new_folder",
                &t!("sftp_ctx_new_folder"),
                true,
                false,
            ) {
                ui_state.dialog = Some(SftpDialog::NewFolder {
                    side: menu.side,
                    parent_path: panel.path.clone(),
                    name: String::new(),
                });
                close_menu = true;
            }

            let hidden_lbl = if panel.show_hidden {
                &*t!("sftp_hide_hidden")
            } else {
                &*t!("sftp_show_hidden")
            };
            if draw_menu_item(
                ui, rect, &mut y, "sftp_act", "hidden", hidden_lbl, true, false,
            ) {
                panel.show_hidden = !panel.show_hidden;
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "perms",
                &t!("sftp_ctx_edit_perms"),
                has_single,
                false,
            ) && let Some(entry) = &single_entry
            {
                ui_state.dialog = Some(SftpDialog::EditPermissions {
                    side: menu.side,
                    path: join_path(&panel.path, &entry.name),
                    parent_path: panel.path.clone(),
                    mode_bits: parse_perms_mode(&entry.perms, entry.is_dir),
                    owner: entry.owner.clone().unwrap_or_else(|| "--".to_string()),
                    group: entry.group.clone().unwrap_or_else(|| "--".to_string()),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "select_all",
                &t!("sftp_select_all"),
                true,
                false,
            ) {
                let names: Vec<String> = panel
                    .visible_entries()
                    .into_iter()
                    .map(|e| e.name.clone())
                    .collect();
                panel.selected_items.clear();
                panel.selected = names.first().cloned();
                for n in names {
                    panel.selected_items.insert(n);
                }
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_act",
                "close",
                &t!("close"),
                true,
                true,
            ) {
                out = Some(SftpViewAction::ClosePane(menu.side));
                close_menu = true;
            }
        });

    if close_menu || (!menu.just_opened && area_resp.response.clicked_elsewhere()) {
        ui_state.actions_menu = None;
    } else if let Some(m) = &mut ui_state.actions_menu {
        m.just_opened = false;
    }

    out
}

pub(super) fn render_context_menu(
    ctx: &egui::Context,
    ui_state: &mut SftpUiState,
    left_panel: &PanelState,
    left_browsable: bool,
    right_panel: &PanelState,
    right_browsable: bool,
    _lang: Language,
) -> Option<SftpViewAction> {
    let menu = ui_state.context_menu.clone()?;
    let mut out = None;
    let mut close_menu = false;

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui_state.context_menu = None;
        return None;
    }

    let other_browsable = match menu.side {
        PaneSide::Left => right_browsable,
        PaneSide::Right => left_browsable,
    };
    let panel = match menu.side {
        PaneSide::Left => left_panel,
        PaneSide::Right => right_panel,
    };
    let panel_path = &panel.path;
    let selected_entries = if let Some(target) = &menu.target {
        let mut entries = panel.selected_entries();
        if entries.is_empty() {
            entries.push(target.clone());
        }
        entries
    } else {
        Vec::new()
    };

    let is_target = !selected_entries.is_empty();
    let single_entry = (selected_entries.len() == 1).then(|| &selected_entries[0]);
    let is_single_file = single_entry.is_some_and(|e| !e.is_dir);
    let item_count = if is_single_file {
        8
    } else if is_target {
        7
    } else {
        9
    };
    let previewable = single_entry.filter(|e| can_preview(e));
    let editable_text = single_entry.filter(|e| !can_preview(e) && can_edit_text(e));
    let item_count =
        item_count + usize::from(previewable.is_some()) + usize::from(editable_text.is_some());
    let menu_h = item_count as f32 * ITEM_H + 12.0;

    let screen = ctx.content_rect();
    let x = menu.pos.x.min(screen.right() - MENU_W - 8.0).max(8.0);
    let y = menu.pos.y.min(screen.bottom() - menu_h - 8.0).max(8.0);
    let menu_rect = Rect::from_min_size(pos2(x, y), vec2(MENU_W, menu_h));

    let area_resp = egui::Area::new(Id::unique("sftp_ctx_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(menu_rect.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(menu_rect.size(), Sense::hover());
            paint_menu_card(ui.painter(), rect);
            let mut y = rect.top() + 6.0;

            if let Some(entry) = previewable
                && draw_menu_item(
                    ui,
                    rect,
                    &mut y,
                    "sftp_ctx",
                    "preview",
                    &t!("sftp_ctx_preview"),
                    true,
                    false,
                )
            {
                out = Some(SftpViewAction::Preview {
                    side: menu.side,
                    entry: entry.clone(),
                });
                close_menu = true;
            }

            if let Some(entry) = editable_text
                && draw_menu_item(
                    ui,
                    rect,
                    &mut y,
                    "sftp_ctx",
                    "quick_edit",
                    &t!("sftp_ctx_quick_edit"),
                    true,
                    false,
                )
            {
                out = Some(SftpViewAction::OpenTextEditor {
                    side: menu.side,
                    entry: entry.clone(),
                });
                close_menu = true;
            }

            if !is_target {
                let _ = draw_menu_item(
                    ui,
                    rect,
                    &mut y,
                    "sftp_ctx",
                    "open",
                    &t!("sftp_ctx_open"),
                    false,
                    false,
                );
                let _ = draw_menu_item(
                    ui,
                    rect,
                    &mut y,
                    "sftp_ctx",
                    "open_with",
                    &t!("sftp_ctx_open_with"),
                    false,
                    false,
                );
            } else if is_single_file
                && draw_menu_item(
                    ui,
                    rect,
                    &mut y,
                    "sftp_ctx",
                    "open_with",
                    &t!("sftp_ctx_open_with"),
                    true,
                    false,
                )
                && let Some(entry) = single_entry
            {
                out = Some(SftpViewAction::OpenWith {
                    side: menu.side,
                    entry: entry.clone(),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_ctx",
                "copy",
                &t!("sftp_ctx_copy_to_target"),
                is_target && other_browsable,
                false,
            ) {
                out = Some(SftpViewAction::CopyToTarget {
                    from: menu.side,
                    entries: selected_entries.clone(),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_ctx",
                "rename",
                &t!("sftp_ctx_rename"),
                single_entry.is_some(),
                false,
            ) && let Some(entry) = single_entry
            {
                ui_state.dialog = Some(SftpDialog::Rename {
                    side: menu.side,
                    old_path: join_path(panel_path, &entry.name),
                    new_name: entry.name.clone(),
                });
                close_menu = true;
            }

            let ctx_delete_label = if selected_entries.len() > 1 {
                format!("{} ({})", &*t!("sftp_ctx_delete"), selected_entries.len())
            } else {
                t!("sftp_ctx_delete").to_string()
            };
            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_ctx",
                "delete",
                &ctx_delete_label,
                is_target,
                true,
            ) {
                ui_state.dialog = Some(SftpDialog::DeleteConfirm {
                    side: menu.side,
                    items: selected_entries
                        .iter()
                        .map(|entry| DeleteItem {
                            path: join_path(panel_path, &entry.name),
                            name: entry.name.clone(),
                            is_dir: entry.is_dir,
                        })
                        .collect(),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_ctx",
                "refresh",
                &t!("sftp_ctx_refresh"),
                true,
                false,
            ) {
                out = Some(SftpViewAction::Refresh(menu.side));
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_ctx",
                "new_folder",
                &t!("sftp_ctx_new_folder"),
                true,
                false,
            ) {
                ui_state.dialog = Some(SftpDialog::NewFolder {
                    side: menu.side,
                    parent_path: panel_path.clone(),
                    name: String::new(),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_ctx",
                "perms",
                &t!("sftp_ctx_edit_perms"),
                single_entry.is_some(),
                false,
            ) && let Some(entry) = single_entry
            {
                ui_state.dialog = Some(SftpDialog::EditPermissions {
                    side: menu.side,
                    path: join_path(panel_path, &entry.name),
                    parent_path: panel_path.clone(),
                    mode_bits: parse_perms_mode(&entry.perms, entry.is_dir),
                    owner: entry.owner.clone().unwrap_or_else(|| "--".to_string()),
                    group: entry.group.clone().unwrap_or_else(|| "--".to_string()),
                });
                close_menu = true;
            }

            if draw_menu_item(
                ui,
                rect,
                &mut y,
                "sftp_ctx",
                "terminal",
                &t!("term_path_new_tab"),
                true,
                false,
            ) {
                out = Some(SftpViewAction::OpenTerminalAt {
                    side: menu.side,
                    path: match single_entry {
                        Some(entry) if entry.is_dir => join_path(panel_path, &entry.name),
                        _ => panel_path.clone(),
                    },
                });
                close_menu = true;
            }
        });

    if close_menu || (!menu.just_opened && area_resp.response.clicked_elsewhere()) {
        ui_state.context_menu = None;
    } else if let Some(m) = &mut ui_state.context_menu {
        m.just_opened = false;
    }

    out
}

pub(super) fn render_bookmarks_menu(
    ctx: &egui::Context,
    ui_state: &mut SftpUiState,
    left_panel: &mut PanelState,
    left_bookmarks: &[String],
    right_panel: &mut PanelState,
    right_bookmarks: &[String],
    _lang: Language,
) -> Option<SftpViewAction> {
    let menu = ui_state.bookmarks_menu.clone()?;
    let mut out = None;
    let mut close_menu = false;

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        ui_state.bookmarks_menu = None;
        return None;
    }

    let (panel, bookmarks) = match menu.side {
        PaneSide::Left => (left_panel, left_bookmarks),
        PaneSide::Right => (right_panel, right_bookmarks),
    };
    let current_path = panel.path.clone();
    let is_bookmarked = bookmarks.iter().any(|b| b == &current_path);

    let bm_w = 290.0_f32;
    let visible_rows = bookmarks.len().min(8);
    let list_h = if bookmarks.is_empty() {
        32.0
    } else {
        visible_rows as f32 * ITEM_H
    };
    let menu_h = ITEM_H + 10.0 + list_h + 12.0;

    let screen = ctx.content_rect();
    let x = (menu.anchor.right() - bm_w)
        .min(screen.right() - bm_w - 8.0)
        .max(8.0);
    let y = (menu.anchor.bottom() + 4.0)
        .min(screen.bottom() - menu_h - 8.0)
        .max(8.0);
    let menu_rect = Rect::from_min_size(pos2(x, y), vec2(bm_w, menu_h));

    let area_resp = egui::Area::new(Id::unique("sftp_bookmarks_menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(menu_rect.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(menu_rect.size(), Sense::hover());
            paint_menu_card(ui.painter(), rect);
            let mut cur_y = rect.top() + 6.0;

            // Toggle bookmark for current folder
            let toggle_rect =
                Rect::from_min_size(pos2(rect.left() + 6.0, cur_y), vec2(bm_w - 12.0, ITEM_H));
            let toggle_resp = ui
                .interact(toggle_rect, Id::unique("sftp_bm_toggle"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if toggle_resp.hovered() {
                ui.painter()
                    .rect_filled(toggle_rect, CornerRadius::same(6), theme::shade(16));
            }
            icons::paint(
                ui.painter(),
                pos2(toggle_rect.left() + 18.0, toggle_rect.center().y),
                if is_bookmarked {
                    regular::TRASH
                } else {
                    regular::PLUS
                },
                14.0,
                if is_bookmarked {
                    theme::danger()
                } else {
                    theme::accent()
                },
                IconStyle::Regular,
            );
            let toggle_label = if is_bookmarked {
                t!("sftp_bookmark_remove_current")
            } else {
                t!("sftp_bookmark_add_current")
            };
            ui.painter().text(
                pos2(toggle_rect.left() + 34.0, toggle_rect.center().y),
                Align2::LEFT_CENTER,
                &*toggle_label,
                theme::medium(12.5),
                if is_bookmarked {
                    theme::danger()
                } else {
                    theme::accent()
                },
            );
            if toggle_resp.clicked() {
                out = Some(SftpViewAction::ToggleBookmark {
                    side: menu.side,
                    path: current_path.clone(),
                });
                close_menu = true;
            }
            cur_y += ITEM_H + 4.0;

            ui.painter().line_segment(
                [
                    pos2(rect.left() + 10.0, cur_y),
                    pos2(rect.right() - 10.0, cur_y),
                ],
                Stroke::new(1.0, theme::separator()),
            );
            cur_y += 6.0;

            if bookmarks.is_empty() {
                ui.painter().text(
                    pos2(rect.center().x, cur_y + 14.0),
                    Align2::CENTER_CENTER,
                    &*t!("sftp_bookmarks_empty"),
                    theme::regular(12.0),
                    theme::text_muted(),
                );
            } else {
                let list_rect = Rect::from_min_size(pos2(rect.left(), cur_y), vec2(bm_w, list_h));
                let mut list_ui = ui.new_child(egui::UiBuilder::new().max_rect(list_rect));
                egui::ScrollArea::vertical()
                    .id_salt("sftp_bm_scroll")
                    .auto_shrink([false, false])
                    .show(&mut list_ui, |ui| {
                        for (idx, bm) in bookmarks.iter().enumerate() {
                            let (row_rect, _) =
                                ui.allocate_exact_size(vec2(bm_w, ITEM_H), Sense::hover());
                            let item_rect = Rect::from_min_max(
                                pos2(row_rect.left() + 6.0, row_rect.top()),
                                pos2(row_rect.right() - 32.0, row_rect.bottom()),
                            );
                            let del_rect = Rect::from_center_size(
                                pos2(row_rect.right() - 18.0, row_rect.center().y),
                                vec2(22.0, 22.0),
                            );
                            let resp = ui
                                .interact(
                                    item_rect,
                                    Id::unique(("sftp_bm_item", idx)),
                                    Sense::click(),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(bm);
                            let del_resp = ui
                                .interact(
                                    del_rect,
                                    Id::unique(("sftp_bm_del", idx)),
                                    Sense::click(),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            let p = ui.painter();
                            if resp.hovered() {
                                p.rect_filled(item_rect, CornerRadius::same(6), theme::shade(16));
                            }
                            if del_resp.hovered() {
                                p.rect_filled(del_rect, CornerRadius::same(5), theme::shade(18));
                            }
                            icons::paint(
                                p,
                                pos2(item_rect.left() + 14.0, item_rect.center().y),
                                regular::FOLDER_SIMPLE,
                                14.0,
                                if bm == &current_path {
                                    theme::accent()
                                } else {
                                    theme::text_muted()
                                },
                                IconStyle::Regular,
                            );
                            let text_clip = Rect::from_min_max(
                                pos2(item_rect.left() + 28.0, item_rect.top()),
                                pos2(item_rect.right() - 4.0, item_rect.bottom()),
                            );
                            p.with_clip_rect(text_clip).text(
                                pos2(item_rect.left() + 28.0, item_rect.center().y),
                                Align2::LEFT_CENTER,
                                bm,
                                theme::regular(12.5),
                                if bm == &current_path {
                                    theme::accent()
                                } else {
                                    theme::text_primary()
                                },
                            );
                            icons::paint(
                                p,
                                del_rect.center(),
                                regular::X,
                                12.0,
                                if del_resp.hovered() {
                                    theme::danger()
                                } else {
                                    theme::text_muted()
                                },
                                IconStyle::Regular,
                            );
                            if resp.clicked() {
                                if bm != &panel.path {
                                    panel.navigate(bm.clone());
                                    out = Some(SftpViewAction::Navigate {
                                        side: menu.side,
                                        path: bm.clone(),
                                    });
                                }
                                close_menu = true;
                            }
                            if del_resp.clicked() {
                                out = Some(SftpViewAction::RemoveBookmark {
                                    side: menu.side,
                                    path: bm.clone(),
                                });
                            }
                        }
                    });
            }
        });

    if close_menu || (!menu.just_opened && area_resp.response.clicked_elsewhere()) {
        ui_state.bookmarks_menu = None;
    } else if let Some(m) = &mut ui_state.bookmarks_menu {
        m.just_opened = false;
    }

    out
}
