//! Full-window preview of an image (with gallery navigation & zoom) and quick text editor.

use super::state::{PaneSide, SftpViewAction, TextEditorState};
use crate::ui::media::icons::{self, IconStyle, bold, regular};
use crate::ui::theme;
use egui::{
    Align2, Color32, ColorImage, CornerRadius, Id, Key, Rect, Sense, Stroke, TextureHandle, pos2,
    vec2,
};
use image::{DynamicImage, ImageDecoder, ImageReader};
use rust_i18n::t;
use std::io::Cursor;
use std::sync::mpsc::{Receiver, channel};

/// Graphics cards limit the size of a texture, and no window needs more.
const MAX_SIDE: u32 = 2048;

enum Content {
    Downloading,
    Decoding(Receiver<Result<ColorImage, String>>),
    Ready(TextureHandle),
    Failed(String),
}

pub struct ImagePreview {
    /// Pane this preview belongs to (used for gallery stepping).
    pub side: PaneSide,
    /// Where the image is, to ignore the answer to a preview that was closed.
    pub path: String,
    pub name: String,
    pub index: usize,
    pub total: usize,
    pub zoom: f32,
    content: Content,
}

impl ImagePreview {
    pub fn new(side: PaneSide, path: String, name: String, index: usize, total: usize) -> Self {
        Self {
            side,
            path,
            name,
            index,
            total,
            zoom: 1.0,
            content: Content::Downloading,
        }
    }

    /// Reads and decodes in the background: a photo takes long enough to be noticed.
    pub fn load(
        &mut self,
        ctx: &egui::Context,
        read: impl FnOnce() -> anyhow::Result<Vec<u8>> + Send + 'static,
    ) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let image = read().and_then(|bytes| decode(&bytes));
            let _ = tx.send(image.map_err(|e| format!("{e:#}")));
            ctx.request_repaint();
        });
        self.content = Content::Decoding(rx);
    }

    pub fn fail(&mut self, error: String) {
        self.content = Content::Failed(error);
    }
}

fn decode(bytes: &[u8]) -> anyhow::Result<ColorImage> {
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()?
        .into_decoder()?;
    // Phones save photos sideways, with a note on how to turn them.
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    if image.width().max(image.height()) > MAX_SIDE {
        image = image.thumbnail(MAX_SIDE, MAX_SIDE);
    }
    let image = image.to_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

pub fn render_preview(
    ctx: &egui::Context,
    preview: &mut Option<ImagePreview>,
) -> Option<SftpViewAction> {
    let Some(open) = preview else { return None };
    if let Content::Decoding(rx) = &open.content
        && let Ok(result) = rx.try_recv()
    {
        open.content = match result {
            Ok(image) => {
                Content::Ready(ctx.load_texture("sftp_preview", image, Default::default()))
            }
            Err(e) => Content::Failed(e),
        };
    }

    // Keyboard shortcuts: Left/Right gallery navigation, +/-/0 zoom, Esc close.
    let mut step_delta: isize = 0;
    let mut close = false;
    ctx.input(|i| {
        if i.key_pressed(Key::Escape) {
            close = true;
        }
        if open.total > 1 {
            if i.key_pressed(Key::ArrowLeft) {
                step_delta = -1;
            } else if i.key_pressed(Key::ArrowRight) {
                step_delta = 1;
            }
        }
        if i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals) {
            open.zoom = (open.zoom * 1.25).clamp(0.25, 5.0);
        } else if i.key_pressed(Key::Minus) {
            open.zoom = (open.zoom / 1.25).clamp(0.25, 5.0);
        } else if i.key_pressed(Key::Num0) {
            open.zoom = 1.0;
        }
        let scroll_y = i.smooth_scroll_delta.y;
        if scroll_y.abs() > 1.0 {
            let factor = if scroll_y > 0.0 { 1.1 } else { 1.0 / 1.1 };
            open.zoom = (open.zoom * factor).clamp(0.25, 5.0);
        }
    });

    let screen = ctx.content_rect();
    let mut clicked_bg = false;
    egui::Area::new(Id::unique("sftp_preview"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            let painter = ui.painter();
            painter.rect_filled(rect, 0.0, Color32::from_black_alpha(228));

            let message = match &open.content {
                Content::Ready(texture) => {
                    let room = Rect::from_min_max(
                        rect.min + vec2(68.0, 28.0),
                        rect.max - vec2(68.0, 56.0),
                    );
                    let size = texture.resolution_vec2();
                    // Small images keep their size instead of turning blurry.
                    let base_scale = (room.width() / size.x).min(room.height() / size.y).min(1.0);
                    let scale = base_scale * open.zoom;
                    let img_rect = Rect::from_center_size(room.center(), size * scale);
                    painter.with_clip_rect(room).image(
                        texture.id(),
                        img_rect,
                        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    None
                }
                Content::Failed(e) => Some(t!("sftp_preview_failed", error = e).into_owned()),
                _ => Some(t!("sftp_preview_loading").into_owned()),
            };
            if let Some(message) = message {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    message,
                    theme::regular(14.0),
                    Color32::WHITE,
                );
            }

            // Close button (top-right)
            let close_rect = Rect::from_center_size(
                pos2(rect.right() - 28.0, rect.top() + 28.0),
                vec2(34.0, 34.0),
            );
            let close_resp = ui
                .interact(close_rect, Id::unique("sftp_preview_close"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            painter.rect_filled(
                close_rect,
                CornerRadius::same(17),
                if close_resp.hovered() {
                    Color32::from_white_alpha(45)
                } else {
                    Color32::from_white_alpha(22)
                },
            );
            icons::paint(
                painter,
                close_rect.center(),
                regular::X,
                16.0,
                Color32::WHITE,
                IconStyle::Regular,
            );
            if close_resp.clicked() {
                close = true;
            }

            // Prev / Next gallery buttons when folder has >1 images
            let mut nav_clicked = false;
            if open.total > 1 {
                let prev_rect = Rect::from_center_size(
                    pos2(rect.left() + 34.0, rect.center().y),
                    vec2(42.0, 42.0),
                );
                let prev_resp = ui
                    .interact(prev_rect, Id::unique("sftp_preview_prev"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                painter.rect_filled(
                    prev_rect,
                    CornerRadius::same(21),
                    if prev_resp.hovered() {
                        Color32::from_white_alpha(52)
                    } else {
                        Color32::from_white_alpha(24)
                    },
                );
                icons::paint_rotated(
                    painter,
                    prev_rect.center(),
                    bold::CARET_DOWN,
                    16.0,
                    Color32::WHITE,
                    IconStyle::Bold,
                    std::f32::consts::FRAC_PI_2,
                );
                if prev_resp.clicked() {
                    step_delta = -1;
                    nav_clicked = true;
                }

                let next_rect = Rect::from_center_size(
                    pos2(rect.right() - 34.0, rect.center().y),
                    vec2(42.0, 42.0),
                );
                let next_resp = ui
                    .interact(next_rect, Id::unique("sftp_preview_next"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                painter.rect_filled(
                    next_rect,
                    CornerRadius::same(21),
                    if next_resp.hovered() {
                        Color32::from_white_alpha(52)
                    } else {
                        Color32::from_white_alpha(24)
                    },
                );
                icons::paint_rotated(
                    painter,
                    next_rect.center(),
                    bold::CARET_DOWN,
                    16.0,
                    Color32::WHITE,
                    IconStyle::Bold,
                    -std::f32::consts::FRAC_PI_2,
                );
                if next_resp.clicked() {
                    step_delta = 1;
                    nav_clicked = true;
                }
            }

            // Bottom caption: "3 / 12 — name.jpg  (100%)"
            let zoom_pct = (open.zoom * 100.0).round() as u32;
            let caption_text = if open.total > 1 {
                format!(
                    "{} / {}  —  {}  ({zoom_pct}%)",
                    open.index + 1,
                    open.total,
                    open.name
                )
            } else {
                format!("{}  ({zoom_pct}%)", open.name)
            };
            let caption = pos2(rect.center().x, rect.bottom() - 24.0);
            painter.text(
                caption,
                Align2::CENTER_CENTER,
                caption_text,
                theme::regular(13.0),
                Color32::from_gray(220),
            );

            if response.clicked() && !nav_clicked && !close_resp.clicked() {
                clicked_bg = true;
            }
        });

    if close || clicked_bg {
        *preview = None;
        return None;
    }
    if step_delta != 0 {
        return Some(SftpViewAction::PreviewStep(step_delta));
    }
    None
}

pub fn render_text_editor(
    ctx: &egui::Context,
    editor: &mut Option<TextEditorState>,
) -> Option<SftpViewAction> {
    let state = editor.as_mut()?;
    let mut out = None;
    let mut close = false;

    let save_hotkey = ctx.input(|i| i.modifiers.command && i.key_pressed(Key::S));
    let esc_pressed = ctx.input(|i| i.key_pressed(Key::Escape));

    let screen = ctx.content_rect();
    let modal_w = (screen.width() * 0.72).clamp(480.0, 920.0);
    let modal_h = (screen.height() * 0.76).clamp(360.0, 740.0);
    let modal_rect = Rect::from_center_size(screen.center(), vec2(modal_w, modal_h));

    egui::Area::new(Id::unique("sftp_text_editor_backdrop"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (bg_rect, bg_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(bg_rect, 0.0, Color32::from_black_alpha(150));
            if bg_resp.clicked() && !state.is_dirty() {
                close = true;
            }
        });

    egui::Area::new(Id::unique("sftp_text_editor_modal"))
        .order(egui::Order::Tooltip)
        .fixed_pos(modal_rect.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(modal_rect.size(), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(12), theme::popover_bg());
            p.rect_stroke(
                rect,
                CornerRadius::same(12),
                Stroke::new(1.0, theme::separator()),
                egui::StrokeKind::Inside,
            );

            // Header (44px)
            let header = Rect::from_min_size(rect.min, vec2(rect.width(), 44.0));
            p.line_segment(
                [header.left_bottom(), header.right_bottom()],
                Stroke::new(1.0, theme::separator()),
            );

            let dirty_dot = if state.is_dirty() { " •" } else { "" };
            p.text(
                pos2(header.left() + 16.0, header.center().y),
                Align2::LEFT_CENTER,
                format!("{}{}", state.name, dirty_dot),
                theme::semibold(13.5),
                theme::text_primary(),
            );

            // Close X button
            let close_rect = Rect::from_center_size(
                pos2(header.right() - 22.0, header.center().y),
                vec2(28.0, 28.0),
            );
            let close_resp = ui
                .interact(close_rect, Id::unique("sftp_te_close"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if close_resp.hovered() {
                p.rect_filled(close_rect, CornerRadius::same(6), theme::shade(18));
            }
            icons::paint(
                p,
                close_rect.center(),
                regular::X,
                14.0,
                theme::text_muted(),
                IconStyle::Regular,
            );
            if close_resp.clicked() {
                close = true;
            }

            // Save button
            let can_save = !state.loading && !state.saving && state.is_dirty();
            let save_label = if state.saving {
                t!("sftp_editor_saving").to_string()
            } else {
                t!("sftp_editor_save").to_string()
            };
            let save_w = 88.0;
            let save_rect = Rect::from_min_size(
                pos2(close_rect.left() - save_w - 10.0, header.center().y - 14.0),
                vec2(save_w, 28.0),
            );
            let save_resp = ui.interact(
                save_rect,
                Id::unique("sftp_te_save"),
                if can_save {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let save_bg = if can_save {
                if save_resp.hovered() {
                    theme::accent().linear_multiply(1.1)
                } else {
                    theme::accent()
                }
            } else {
                theme::shade(16)
            };
            p.rect_filled(save_rect, CornerRadius::same(6), save_bg);
            p.text(
                save_rect.center(),
                Align2::CENTER_CENTER,
                save_label,
                theme::medium(12.5),
                if can_save {
                    Color32::WHITE
                } else {
                    theme::text_disabled()
                },
            );
            if can_save
                && (save_resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                    || save_hotkey)
            {
                state.saving = true;
                state.error = None;
                out = Some(SftpViewAction::SaveTextFile {
                    side: state.side,
                    path: state.path.clone(),
                    content: state.content.clone(),
                });
            }

            // Saved notice pill
            let now = ui.input(|i| i.time);
            if state.saved_notice_until.is_some_and(|t| now < t) {
                p.text(
                    pos2(save_rect.left() - 12.0, header.center().y),
                    Align2::RIGHT_CENTER,
                    &*t!("sftp_editor_saved"),
                    theme::medium(12.0),
                    theme::ACCENT_GREEN,
                );
            }

            // Optional error banner
            let mut body_top = header.bottom();
            if let Some(err) = &state.error {
                let err_rect =
                    Rect::from_min_size(pos2(rect.left(), body_top), vec2(rect.width(), 26.0));
                p.rect_filled(
                    err_rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(220, 60, 60, 32),
                );
                p.text(
                    pos2(err_rect.left() + 14.0, err_rect.center().y),
                    Align2::LEFT_CENTER,
                    err,
                    theme::regular(12.0),
                    theme::danger(),
                );
                body_top = err_rect.bottom();
            }

            // Footer status bar (26px)
            let footer = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 26.0), rect.max);
            p.line_segment(
                [footer.left_top(), footer.right_top()],
                Stroke::new(1.0, theme::separator()),
            );
            p.text(
                pos2(footer.left() + 14.0, footer.center().y),
                Align2::LEFT_CENTER,
                &state.path,
                theme::regular(11.0),
                theme::text_muted(),
            );
            let lines = state.content.lines().count().max(1);
            p.text(
                pos2(footer.right() - 14.0, footer.center().y),
                Align2::RIGHT_CENTER,
                format!("{lines} lines  •  Ctrl+S"),
                theme::regular(11.0),
                theme::text_muted(),
            );

            let body = Rect::from_min_max(
                pos2(rect.left() + 10.0, body_top + 8.0),
                pos2(rect.right() - 10.0, footer.top() - 8.0),
            );
            let mut body_ui = ui.new_child(egui::UiBuilder::new().max_rect(body));
            if state.loading {
                body_ui.centered_and_justified(|ui| {
                    ui.label(
                        egui::RichText::new(&*t!("sftp_preview_loading"))
                            .font(theme::regular(13.0))
                            .color(theme::text_muted()),
                    );
                });
            } else {
                egui::ScrollArea::both()
                    .id_salt("sftp_text_editor_scroll")
                    .auto_shrink([false, false])
                    .show(&mut body_ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut state.content)
                                .font(egui::FontId::monospace(12.5))
                                .code_editor()
                                .frame(egui::Frame::NONE)
                                .desired_width(body.width().max(300.0))
                                .desired_rows(24),
                        );
                    });
            }
        });

    if close || esc_pressed {
        *editor = None;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_and_shrinks_images() {
        let mut png = Vec::new();
        DynamicImage::new_rgb8(4096, 1024)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(decode(&png).unwrap().resolution(), [2048, 512]);
        assert!(decode(b"not an image").is_err());
    }
}
