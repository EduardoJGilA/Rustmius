//! Full-window preview of an image, local or remote, without saving it anywhere.

use crate::ui::theme;
use egui::{Align2, Color32, ColorImage, Id, Key, Rect, Sense, TextureHandle, pos2, vec2};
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
    /// Where the image is, to ignore the answer to a preview that was closed.
    pub path: String,
    name: String,
    content: Content,
}

impl ImagePreview {
    pub fn new(path: String, name: String) -> Self {
        Self {
            path,
            name,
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

pub fn render_preview(ctx: &egui::Context, preview: &mut Option<ImagePreview>) {
    let Some(open) = preview else { return };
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

    let screen = ctx.content_rect();
    let clicked = egui::Area::new(Id::unique("sftp_preview"))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            let painter = ui.painter();
            painter.rect_filled(rect, 0.0, Color32::from_black_alpha(225));
            let caption = pos2(rect.center().x, rect.bottom() - 24.0);
            painter.text(
                caption,
                Align2::CENTER_CENTER,
                &open.name,
                theme::regular(13.0),
                Color32::from_gray(210),
            );
            let message = match &open.content {
                Content::Ready(texture) => {
                    let room = Rect::from_min_max(
                        rect.min + vec2(24.0, 24.0),
                        rect.max - vec2(24.0, 48.0),
                    );
                    let size = texture.resolution_vec2();
                    // Small images keep their size instead of turning blurry.
                    let scale = (room.width() / size.x).min(room.height() / size.y).min(1.0);
                    painter.image(
                        texture.id(),
                        Rect::from_center_size(room.center(), size * scale),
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
            response.clicked()
        })
        .inner;
    if clicked || ctx.input(|i| i.key_pressed(Key::Escape)) {
        *preview = None;
    }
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
