//! Plain text previews for terminals and redirected output.
use crate::{Raster, Result};

const RAMP: &[u8] = b" .:-=+*#%@";

impl Raster {
    /// Fit the entire raster inside the given character bounds. Assumes a
    /// character is twice as tall as it is wide. Each line ends with LF.
    /// Any positive area of a tinted mask marks its character with `X`.
    pub fn ascii(&self, columns: usize, rows: usize) -> Result<String> {
        if !(1..=512).contains(&columns) || !(1..=256).contains(&rows) {
            return Err("preview needs 1–512 columns and 1–256 rows".into());
        }
        let [w, h] = self.size;
        // Fit each tile into whole cells so no character mixes slices.
        let [nx, ny] = self.grid;
        let (cols, rows) = (columns / nx, rows / ny);
        if cols == 0 || rows == 0 {
            return Err("preview needs at least one character per grid tile".into());
        }
        let (tw, th) = (w / nx, h / ny);
        let (cw, ch) = if cols * th <= rows * 2 * tw {
            (cols * nx, ((cols * th + tw) / (2 * tw)).max(1) * ny)
        } else {
            (((rows * 2 * tw + th / 2) / th).max(1) * nx, rows * ny)
        };
        let full = (w * h) as u64 * 255;
        let mut text = String::with_capacity((cw + 1) * ch);
        for row in 0..ch {
            for col in 0..cw {
                // Use integer boundaries in a common grid. A source pixel
                // covers cw × ch units and a character covers w × h units.
                let (left, right) = (col * w, (col + 1) * w);
                let (top, bottom) = (row * h, (row + 1) * h);
                let mut sum = 0_u64;
                let mut masked = false;
                for y in top / ch..bottom.div_ceil(ch) {
                    let dy = bottom.min((y + 1) * ch) - top.max(y * ch);
                    for x in left / cw..right.div_ceil(cw) {
                        let dx = right.min((x + 1) * cw) - left.max(x * cw);
                        let start = (y * w + x) * self.channels;
                        let gray = self.pixels[start];
                        // Unmasked RGB pixels have equal components.
                        masked |= self.channels == 3 && gray != self.pixels[start + 2];
                        sum += u64::from(gray) * (dx * dy) as u64;
                    }
                }
                let level = (sum * (RAMP.len() - 1) as u64 + full / 2) / full;
                text.push(if masked {
                    'X'
                } else {
                    RAMP[level as usize] as char
                });
            }
            text.push('\n');
        }
        Ok(text)
    }
}
