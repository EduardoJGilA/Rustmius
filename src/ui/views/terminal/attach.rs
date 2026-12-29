//! Images pasted and files dropped onto a terminal: they are uploaded, and their path is typed.

use crate::core::sftp::{Attachment, AttachmentData};
use crate::core::ssh::SshCommand;
use crate::ui::theme;
use egui::{Align2, Color32, ColorImage, CornerRadius, Rect, Ui, pos2, vec2};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::UnboundedSender;

const ERROR_TIME: Duration = Duration::from_secs(8);

/// What happened to the last files sent.
pub enum AttachNotice {
    Sending,
    Failed(String, Instant),
}

impl AttachNotice {
    pub fn failed(error: String) -> Self {
        Self::Failed(error, Instant::now())
    }
}

fn encode_png(image: &ColorImage) -> Option<Vec<u8>> {
    let pixels: Vec<u8> = image
        .pixels()
        .iter()
        .flat_map(|p| p.to_srgba_unmultiplied())
        .collect();
    let [width, height] = image.resolution();
    let image = image::RgbaImage::from_raw(width as u32, height as u32, pixels)?;
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

pub(super) fn send_image(cmd_tx: &UnboundedSender<SshCommand>, image: Arc<ColorImage>) {
    let cmd_tx = cmd_tx.clone();
    // Compressing a full-screen capture would freeze the window for a moment.
    std::thread::spawn(move || {
        if let Some(png) = encode_png(&image) {
            let _ = cmd_tx.send(SshCommand::Attach(vec![Attachment {
                name: "image.png".into(),
                data: AttachmentData::Bytes(png),
            }]));
        }
    });
}

/// Sends the files dropped on the window, and shows that they can be dropped.
pub(super) fn handle_drop(ui: &Ui, rect: Rect, cmd_tx: &UnboundedSender<SshCommand>) {
    let (hovering, dropped) = ui.input(|i| {
        let dropped: Vec<_> = i
            .raw
            .dropped_files
            .iter()
            .map(|f| f.path().to_path_buf())
            .collect();
        (!i.raw.hovered_files.is_empty(), dropped)
    });
    if !dropped.is_empty() {
        let files = dropped.into_iter().filter_map(|path| {
            Some(Attachment {
                name: path.file_name()?.to_string_lossy().into_owned(),
                data: AttachmentData::File(path),
            })
        });
        let _ = cmd_tx.send(SshCommand::Attach(files.collect()));
    } else if hovering {
        ui.painter()
            .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
        pill(
            ui,
            rect.center(),
            &rust_i18n::t!("term_attach_drop"),
            theme::ACCENT_BLUE,
        );
    }
}

pub fn render_notice(ui: &Ui, rect: Rect, notice: &mut Option<AttachNotice>) {
    let at = pos2(rect.center().x, rect.bottom() - 28.0);
    match notice {
        Some(AttachNotice::Sending) => {
            pill(
                ui,
                at,
                &rust_i18n::t!("term_attach_sending"),
                theme::ACCENT_BLUE,
            );
        }
        Some(AttachNotice::Failed(error, since)) => {
            if since.elapsed() > ERROR_TIME {
                *notice = None;
                return;
            }
            let text = rust_i18n::t!("term_attach_failed", error = error);
            pill(ui, at, &text, theme::danger());
            ui.ctx().request_repaint_after(ERROR_TIME);
        }
        None => {}
    }
}

fn pill(ui: &Ui, center: egui::Pos2, text: &str, fill: Color32) {
    let painter = ui.painter();
    let galley = painter.layout(
        text.to_string(),
        theme::semibold(13.0),
        Color32::WHITE,
        (ui.max_rect().width() - 60.0).max(120.0),
    );
    let rect = Rect::from_center_size(center, galley.size() + vec2(28.0, 14.0));
    painter.rect_filled(rect, CornerRadius::same(10), fill);
    painter.galley(
        Align2::CENTER_CENTER
            .align_size_within_rect(galley.size(), rect)
            .min,
        galley,
        Color32::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_images_become_png() {
        let png = encode_png(&ColorImage::filled([3, 2], Color32::RED)).unwrap();
        let back = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!(
            (back.dimensions(), back.get_pixel(2, 1).0),
            ((3, 2), [255, 0, 0, 255])
        );
    }
}
