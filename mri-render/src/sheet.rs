//! Compare scans already mapped to a common RAS space.
use crate::{IntensityWindow, Raster, Result};
use mri_core::Volume;
use mri_process::{WorldLookup, stats};
use std::io::Write;

const SIDE: usize = 257;
const MID: usize = SIDE / 2;
const STRIDE: usize = SIDE + 2;

/// An axial grid with the same world centre, orientation and scale in every
/// tile. Tiles are row-major in input order. No registration is estimated.
pub struct ContactSheet {
    image: Raster,
    count: usize,
    columns: usize,
    centre: [f64; 3],
    pixel_mm: f64,
    window: Option<IntensityWindow>,
}

impl ContactSheet {
    /// Allocate 1 to 256 tiles. An absent window uses each frame's own range.
    pub fn new(
        count: usize,
        centre: [f64; 3],
        pixel_mm: f64,
        window: Option<IntensityWindow>,
    ) -> Result<Self> {
        if !(1..=256).contains(&count) {
            return Err("a contact sheet needs 1 to 256 inputs".into());
        }
        let radius = MID as f64 * pixel_mm;
        if pixel_mm <= 0. || !centre.iter().all(|v| (v.abs() + radius).is_finite()) {
            return Err("expected a finite centre and positive finite pixel scale".into());
        }
        let columns = (count - 1).isqrt() + 1;
        let width = columns * STRIDE;
        let height = count.div_ceil(columns) * STRIDE;
        let image = Raster {
            size: [width, height],
            grid: [columns, count.div_ceil(columns)],
            pixels: vec![48; width * height],
            channels: 1,
            indices: Vec::new(),
        };
        Ok(Self {
            image,
            count,
            columns,
            centre,
            pixel_mm,
            window,
        })
    }

    fn offset(&self, index: usize) -> Result<usize> {
        if index >= self.count {
            return Err("tile index out of range".into());
        }
        Ok((index / self.columns * STRIDE + 1) * self.image.size[0]
            + index % self.columns * STRIDE
            + 1)
    }

    /// Render an axial section using nearest voxel centres, right towards R
    /// and up towards A. Outside the volume is black. Preserve the old tile
    /// if the centre is outside the scan or the frame is invalid.
    pub fn place(&mut self, index: usize, frame: &Volume) -> Result<()> {
        let start = self.offset(index)?;
        let lookup = WorldLookup::new(frame)?;
        lookup.nearest(self.centre)?.ok_or("centre outside image")?;
        let range = stats(frame)?;
        let window = self.window.unwrap_or_else(|| IntensityWindow::auto(range));
        let [x, y, z] = self.centre;
        let mut tile = vec![[0; SIDE]; SIDE];
        for (row, line) in tile.iter_mut().enumerate() {
            let a = y + (MID as f64 - row as f64) * self.pixel_mm;
            for (column, gray) in line.iter_mut().enumerate() {
                let r = x + (column as f64 - MID as f64) * self.pixel_mm;
                if let Some(ijk) = lookup.nearest([r, a, z])? {
                    *gray = window.gray(frame.get(ijk).expect("lookup checked bounds"));
                }
            }
        }
        for (row, line) in tile.iter().enumerate() {
            let pos = start + row * self.image.size[0];
            self.image.pixels[pos..pos + SIDE].copy_from_slice(line);
        }
        Ok(())
    }

    /// Replace a failed input with a grey X, keeping later indices stable.
    pub fn mark_failed(&mut self, index: usize) -> Result<()> {
        let start = self.offset(index)?;
        for row in 0..SIDE {
            let pos = start + row * self.image.size[0];
            let line = &mut self.image.pixels[pos..pos + SIDE];
            line.fill(16);
            line[row] = 160;
            line[SIDE - 1 - row] = 160;
        }
        Ok(())
    }

    /// Write grayscale pixels without input paths or free-text metadata.
    pub fn write_png(&self, destination: impl Write) -> Result<()> {
        self.image.write_png(destination)
    }
}
