//! Rectangular regions aligned with the stored voxel axes.
use crate::{ProcessError, spatial};
use mri_core::{Geometry, Volume, series_count, voxel_count};
use std::ops::Range;

/// Physical volume of one voxel. The absolute determinant accounts for
/// reflections, rotation, shear and the spatial unit of the active transform.
pub fn voxel_volume_mm3(geometry: &Geometry) -> Result<f64, ProcessError> {
    Ok(spatial::affine(geometry)?
        .fixed_view::<3, 3>(0, 0)
        .determinant()
        .abs())
}

/// A nonempty box on a known spatial grid. Both corner voxels are included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoxelBox {
    shape: [usize; 3],
    low: [usize; 3],
    high: [usize; 3],
}

impl VoxelBox {
    /// Select two opposite corners in any order, rejecting out-of-grid indices.
    pub fn new(shape: [usize; 3], a: [usize; 3], b: [usize; 3]) -> Result<Self, ProcessError> {
        voxel_count(shape).map_err(|_| ProcessError::RegionBounds)?;
        let low = std::array::from_fn(|i| a[i].min(b[i]));
        let high = std::array::from_fn(|i| a[i].max(b[i]));
        if (0..3).any(|i| high[i] >= shape[i]) {
            return Err(ProcessError::RegionBounds);
        }
        Ok(Self { shape, low, high })
    }

    /// Inclusive lower and upper bounds in source index order.
    pub fn corners(self) -> [[usize; 3]; 2] {
        [self.low, self.high]
    }

    /// Number of spatial voxels, independent of the number of frames.
    pub fn count(self) -> usize {
        (0..3).map(|i| self.high[i] - self.low[i] + 1).product()
    }

    fn rows(self) -> impl Iterator<Item = Range<usize>> {
        let [w, h, _] = self.shape;
        let [x0, y0, z0] = self.low;
        let [x1, y1, z1] = self.high;
        (z0..=z1).flat_map(move |z| {
            (y0..=y1).map(move |y| {
                let base = w * (y + h * z);
                base + x0..base + x1 + 1
            })
        })
    }

    /// One spatial mean per x-fastest frame, accumulated in float64 and
    /// rounded once to float32. Reject incomplete frames or nonfinite data.
    pub fn mean_signal(self, samples: &[f32]) -> Result<Vec<f32>, ProcessError> {
        let [w, h, d] = self.shape;
        let size = w * h * d;
        if series_count([w, h, d, samples.len() / size]) != Ok(samples.len()) {
            return Err(ProcessError::GridMismatch);
        }
        samples
            .chunks_exact(size)
            .map(|frame| self.mean(frame))
            .collect()
    }

    /// Measure one frame on this index grid. Check every sample, including
    /// those outside the box, just as for [`Self::mean_signal`].
    pub fn frame_mean(self, frame: &Volume) -> Result<f32, ProcessError> {
        if frame.shape() != self.shape {
            return Err(ProcessError::GridMismatch);
        }
        self.mean(frame.voxels())
    }

    fn mean(self, frame: &[f32]) -> Result<f32, ProcessError> {
        if !frame.iter().all(|x| x.is_finite()) {
            return Err(ProcessError::NonFinite);
        }
        let mut sum = 0.;
        for row in self.rows() {
            for &value in &frame[row] {
                sum += f64::from(value);
            }
        }
        Ok((sum / self.count() as f64) as f32)
    }

    /// Build a 3D binary mask on the same source grid.
    pub fn mask(self, geometry: &Geometry) -> Volume {
        let mut data = vec![0.; self.shape.iter().product()];
        for row in self.rows() {
            data[row].fill(1.);
        }
        let mut mask = Volume::new(self.shape, data).expect("box shape was validated");
        mask.geometry = geometry.clone();
        mask
    }
}
