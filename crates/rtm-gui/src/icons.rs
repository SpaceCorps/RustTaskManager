//! Loads the icons of programs in the background and keeps them.

use eframe::{
    egui::{ColorImage, Context, TextureHandle, TextureOptions, Ui, load::SizedTexture},
    icon_data::from_png_bytes,
};
use rtm_icons::Icon;
use rustc_hash::FxHashMap;
use std::{
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

pub struct Icons {
    /// `None` while an icon loads, and for a program without one.
    known: FxHashMap<String, Option<TextureHandle>>,
    wanted: Sender<String>,
    loaded: Receiver<(String, ColorImage)>,
}

impl Icons {
    pub fn new(context: &Context) -> Self {
        let (wanted, requests) = channel::<String>();
        let (done, loaded) = channel();
        let context = context.clone();
        // Without the thread the app works too, and shows no icons.
        let _ = thread::Builder::new().name("icons".into()).spawn(move || {
            let mut icons = rtm_icons::Icons::default();
            for path in requests {
                if let Some(image) = icons.find(&path).and_then(image) {
                    if done.send((path, image)).is_err() {
                        return;
                    }
                    context.request_repaint();
                }
            }
        });
        Self {
            known: FxHashMap::default(),
            wanted,
            loaded,
        }
    }

    /// Takes over what has been loaded since the last frame.
    pub fn update(&mut self, ui: &Ui) {
        for (path, image) in self.loaded.try_iter() {
            let options = TextureOptions::LINEAR.with_mipmap_mode(None);
            let texture = ui.ctx().load_texture(&path, image, options);
            self.known.insert(path, Some(texture));
        }
    }

    pub fn get(&mut self, path: &str) -> Option<SizedTexture> {
        if path.is_empty() {
            return None;
        }
        if let Some(known) = self.known.get(path) {
            return known.as_ref().map(SizedTexture::from_handle);
        }
        self.known.insert(path.to_owned(), None);
        let _ = self.wanted.send(path.to_owned());
        None
    }
}

fn image(icon: Icon) -> Option<ColorImage> {
    let (size, pixels) = match icon {
        Icon::Rgba { size, pixels } => (size, pixels),
        Icon::Png(file) => {
            let data = from_png_bytes(&file).ok()?;
            ([data.width as usize, data.height as usize], data.rgba)
        }
    };
    // Icons are drawn at 18 points, so a much larger image would look rough.
    let (size, pixels) = shrink(size, pixels);
    Some(ColorImage::from_rgba_unmultiplied(size, &pixels))
}

/// Halves the image until it is near the size on the screen.
fn shrink(mut size: [usize; 2], mut pixels: Vec<u8>) -> ([usize; 2], Vec<u8>) {
    while size[0] >= 96 && size[1] >= 96 {
        let half = [size[0] / 2, size[1] / 2];
        let mut smaller = Vec::with_capacity(half[0] * half[1] * 4);
        for y in 0..half[1] {
            for x in 0..half[0] {
                let corner = (y * 2 * size[0] + x * 2) * 4;
                let below = corner + size[0] * 4;
                let four = [corner, corner + 4, below, below + 4];
                let alpha: u32 = four.iter().map(|&at| u32::from(pixels[at + 3])).sum();
                for channel in 0..3 {
                    // Colors count by their alpha, or edges would turn dark.
                    let sum: u32 = four
                        .iter()
                        .map(|&at| u32::from(pixels[at + channel]) * u32::from(pixels[at + 3]))
                        .sum();
                    smaller.push(sum.checked_div(alpha).unwrap_or(0) as u8);
                }
                smaller.push((alpha / 4) as u8);
            }
        }
        (size, pixels) = (half, smaller);
    }
    (size, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_icons_shrink_without_dark_edges() {
        let mut pixels = vec![0; 128 * 128 * 4];
        // One opaque white pixel in the first group of four.
        pixels[..4].fill(255);
        let (size, pixels) = shrink([128, 128], pixels);
        assert_eq!(size, [64, 64]);
        assert_eq!(pixels.len(), 64 * 64 * 4);
        assert_eq!(pixels[..8], [255, 255, 255, 63, 0, 0, 0, 0]);
    }
}
