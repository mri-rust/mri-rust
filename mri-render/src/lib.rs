//! Local preview of scalar MRI volumes. Anatomical planes require an axis-aligned
//! transform. Native planes display stored indices without anatomical claims.
//!
//! ```
//! use mri_core::Volume;
//! use mri_render::{Snapshot, Slices};
//!
//! let volume = Volume::new([2, 2, 2], (0..8).map(|v| v as f32).collect())?;
//! let options = Snapshot {
//!     slices: Slices::Grid { columns: 2, rows: 1 },
//!     ..Snapshot::default()
//! };
//! let preview = options.render(&volume, None)?;
//! assert_eq!(preview.size(), [4, 2]);
//! let mut png = Vec::new();
//! preview.write_png(&mut png)?;
//! # Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
//! ```

use mri_core::Volume;
use mri_process::{check_mask, spacing_mm, spatial_info, stats};
use std::io::Write;

mod sheet;
pub use sheet::ContactSheet;
mod signal;
pub use signal::SignalTrace;
mod text;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Anatomical views have rightward screen directions R, R, A respectively.
/// Native views have increasing indices across and down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Plane {
    #[default]
    Axial,
    Coronal,
    Sagittal,
    I,
    J,
    K,
}

/// Slice numbers always refer to the original voxel axis, even when flipped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Slices {
    #[default]
    Middle,
    Index(usize),
    /// One slice from the centre of each equal interval in increasing index order.
    Grid {
        columns: usize,
        rows: usize,
    },
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Snapshot {
    pub plane: Plane,
    pub slices: Slices,
    /// Black and white intensities. Defaults to the full volume's finite range.
    pub window: Option<[f32; 2]>,
}

/// Linear mapping from scaled voxel intensities to black through white.
#[derive(Clone, Copy, Debug)]
pub struct IntensityWindow {
    low: f64,
    span: f64,
}

impl IntensityWindow {
    /// Validate explicit black and white levels.
    pub fn new(low: f32, high: f32) -> Result<Self> {
        if !low.is_finite() || !high.is_finite() || low >= high {
            return Err("window needs finite limits with LOW < HIGH".into());
        }
        Ok(Self {
            low: low.into(),
            span: f64::from(high) - f64::from(low),
        })
    }

    /// Use the full range of a volume. Constant images display as black.
    pub fn auto(range: mri_process::Stats) -> Self {
        Self {
            low: range.min.into(),
            span: f64::from(range.max) - f64::from(range.min),
        }
    }

    /// Map a finite intensity to the nearest display level, clipping at both ends.
    pub fn gray(self, value: f32) -> u8 {
        if self.span == 0. {
            return 0;
        }
        ((f64::from(value) - self.low) * 255. / self.span)
            .round()
            .clamp(0., 255.) as u8
    }
}

/// Eight-bit grayscale or interleaved RGB, stored left to right, top to bottom.
pub struct Raster {
    size: [usize; 2],
    grid: [usize; 2],
    pixels: Vec<u8>,
    channels: usize,
    indices: Vec<usize>,
}

impl Raster {
    pub fn size(&self) -> [usize; 2] {
        self.size
    }
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
    pub fn channels(&self) -> usize {
        self.channels
    }
    /// Source indices for each tile in row-major order.
    pub fn slice_indices(&self) -> &[usize] {
        &self.indices
    }

    /// Write just the rendered pixels. No paths or NIfTI metadata are included.
    pub fn write_png(&self, destination: impl Write) -> Result<()> {
        let [width, height] = self.size;
        let mut encoder = png::Encoder::new(destination, width as u32, height as u32);
        encoder.set_color(if self.channels == 1 {
            png::ColorType::Grayscale
        } else {
            png::ColorType::Rgb
        });
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&self.pixels)?;
        writer.finish()?;
        Ok(())
    }
}

/// Mapping from a screen plane to stored voxel indices.
pub struct View {
    /// Source axes corresponding to right, down and through the stack.
    pub axes: [usize; 3],
    /// Whether rightward and downward steps decrease the source index.
    pub flip: [bool; 2],
}

impl Plane {
    /// Maximum tilt in degrees for applying anatomical plane labels.
    pub const MAX_TILT_DEG: f64 = 0.01;

    /// Resolve the same orientation and axis convention used by snapshots.
    pub fn view(self, image: &Volume) -> Result<View> {
        self.view_grid(&image.geometry, image.shape())
    }

    /// Resolve the axes of a spatial grid without copying an image or a series frame.
    pub fn view_grid(self, geometry: &mri_core::Geometry, shape: [usize; 3]) -> Result<View> {
        let native = |axes| {
            Ok(View {
                axes,
                flip: [false; 2],
            })
        };
        // World axes in RAS order. Positive screen y goes down.
        let world = match self {
            Plane::I => return native([1, 2, 0]),
            Plane::J => return native([0, 2, 1]),
            Plane::K => return native([0, 1, 2]),
            Plane::Axial => [0, 1, 2],
            Plane::Coronal => [0, 2, 1],
            Plane::Sagittal => [1, 2, 0],
        };
        let info = spatial_info(geometry, shape).map_err(
            |_| "anatomical planes need a valid transform, use --plane i, j or k for native slices",
        )?;
        if info
            .obliquity_deg
            .iter()
            .any(|&angle| angle > Self::MAX_TILT_DEG)
        {
            return Err("oblique image, use --plane i, j or k for native slices".into());
        }
        let mut axes = [0; 3];
        for (screen, axis) in world.into_iter().enumerate() {
            axes[screen] = info
                .directions
                .iter()
                .position(|dir| dir[axis].abs() > 0.99)
                .ok_or("ambiguous anatomical orientation")?;
        }
        Ok(View {
            axes,
            flip: [
                info.directions[axes[0]][world[0]] < 0.,
                info.directions[axes[1]][world[1]] > 0.,
            ],
        })
    }
}

impl Slices {
    fn layout(self, depth: usize) -> Result<(usize, Vec<usize>)> {
        match self {
            Self::Middle => Ok((1, vec![depth / 2])),
            Self::Index(i) if i < depth => Ok((1, vec![i])),
            Self::Index(_) => Err(format!("slice index must be in 0..{depth}").into()),
            Self::Grid { columns, rows } => {
                let count = columns
                    .checked_mul(rows)
                    .filter(|n| (1..=depth).contains(n))
                    .ok_or("grid must have at least one tile and no more tiles than slices")?;
                // Dimensions are bounded to 32767 by Volume.
                let indices = (0..count)
                    .map(|i| (2 * i + 1) * depth / (2 * count))
                    .collect();
                Ok((columns, indices))
            }
        }
    }
}

const MAX_SIDE: usize = 16384;
const MAX_BYTES: usize = 64 * 1024 * 1024;

// Map destination pixel centres to nearest source voxel centres, including flips.
fn samples(length: usize, pixels: usize, flip: bool, stride: usize) -> Vec<usize> {
    (0..pixels)
        .map(|i| {
            let index = (2 * i + 1) * length / (2 * pixels);
            let source = if flip { length - 1 - index } else { index };
            source * stride
        })
        .collect()
}

impl Snapshot {
    /// Render at the smaller in-plane spacing using nearest neighbours. If
    /// supplied, a same-grid binary mask tints its foreground 50% orange.
    pub fn render(&self, image: &Volume, mask: Option<&Volume>) -> Result<Raster> {
        let shape = image.shape();
        let spacing = spacing_mm(&image.geometry)?;
        let view = self.plane.view(image)?;
        let [x, y, z] = view.axes;
        let (columns, indices) = self.slices.layout(shape[z])?;
        let rows = indices.len() / columns;
        let pitch = spacing[x].min(spacing[y]);
        let dimension = |axis: usize, tiles: usize| -> Result<usize> {
            let pixels = (shape[axis] as f64 * spacing[axis] / pitch).round();
            if pixels > (MAX_SIDE / tiles) as f64 {
                return Err("snapshot exceeds 16384 pixels on one side".into());
            }
            Ok(pixels as usize)
        };
        let tw = dimension(x, columns)?;
        let th = dimension(y, rows)?;
        let width = tw * columns;
        let height = th * rows;
        let channels = if mask.is_some() { 3 } else { 1 };
        let bytes = width * height * channels;
        if bytes > MAX_BYTES {
            return Err("snapshot exceeds 64 MiB of pixels".into());
        }

        if let Some(m) = mask {
            check_mask(image, m)?;
        }
        let range = stats(image)?;
        let window = match self.window {
            None => IntensityWindow::auto(range),
            Some([a, b]) => IntensityWindow::new(a, b)?,
        };
        let strides = [1, shape[0], shape[0] * shape[1]];
        let xs = samples(shape[x], tw, view.flip[0], strides[x]);
        let ys = samples(shape[y], th, view.flip[1], strides[y]);
        let mut pixels = vec![0; bytes];
        for (tile, &slice) in indices.iter().enumerate() {
            let start = (tile / columns) * th * width + (tile % columns) * tw;
            for (row, &dy) in ys.iter().enumerate() {
                let offset = (start + row * width) * channels;
                let line = &mut pixels[offset..offset + tw * channels];
                for (pixel, &dx) in line.chunks_exact_mut(channels).zip(&xs) {
                    let index = slice * strides[z] + dy + dx;
                    let gray = window.gray(image.voxels()[index]);
                    if mask.is_some_and(|m| m.voxels()[index] == 1.) {
                        for (component, tint) in pixel.iter_mut().zip([255, 128, 0]) {
                            *component = (u16::from(gray) + tint).div_ceil(2) as u8;
                        }
                    } else {
                        pixel.fill(gray);
                    }
                }
            }
        }
        Ok(Raster {
            size: [width, height],
            grid: [columns, rows],
            pixels,
            channels,
            indices,
        })
    }
}
