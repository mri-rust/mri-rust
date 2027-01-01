//! Three-dimensional MRI volumes and spatial metadata.
mod series;
pub use series::{Series, Timing, series_count};
use std::fmt;

/// The in-memory limit applies to generated volumes and file input alike.
pub const MAX_VOXELS: usize = 128 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Dimensions,
    Length,
    NonFinite,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Dimensions => {
                "expected positive dimensions up to 32767 and at most 134217728 voxels"
            }
            Self::Length => "voxel count does not match dimensions",
            Self::NonFinite => "intensities and thresholds must be finite",
        })
    }
}

impl std::error::Error for Error {}

/// Validate the shape before allocating a voxel buffer.
pub fn voxel_count(shape: [usize; 3]) -> Result<usize, Error> {
    shape.into_iter().try_fold(1usize, |n, axis| {
        if !(1..=32767).contains(&axis) {
            return Err(Error::Dimensions);
        }
        n.checked_mul(axis)
            .filter(|&len| len <= MAX_VOXELS)
            .ok_or(Error::Dimensions)
    })
}

/// Spatial calibration in the original coordinate system. Codes follow NIfTI-1.
#[derive(Debug, Clone, PartialEq)]
pub struct Geometry {
    pub spacing: [f32; 3],
    pub units: u8,
    pub qform_code: i16,
    pub qfac: f32,
    pub quaternion: [f32; 3],
    pub offset: [f32; 3],
    pub sform_code: i16,
    pub affine: [[f32; 4]; 3],
}

impl Default for Geometry {
    /// Unit spacing in millimetres, identity affine.
    fn default() -> Self {
        Self {
            spacing: [1.; 3],
            units: 2,
            qform_code: 0,
            qfac: 1.,
            quaternion: [0.; 3],
            offset: [0.; 3],
            sform_code: 2,
            affine: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]],
        }
    }
}

/// A nonempty scalar image. The x coordinate varies fastest, then y, then z.
#[derive(Clone, PartialEq)]
pub struct Volume {
    shape: [usize; 3],
    voxels: Vec<f32>,
    pub geometry: Geometry,
}

impl Volume {
    pub fn new(shape: [usize; 3], voxels: Vec<f32>) -> Result<Self, Error> {
        if voxel_count(shape)? != voxels.len() {
            return Err(Error::Length);
        }
        Ok(Self {
            shape,
            voxels,
            geometry: Geometry::default(),
        })
    }

    pub fn shape(&self) -> [usize; 3] {
        self.shape
    }

    pub fn voxels(&self) -> &[f32] {
        &self.voxels
    }

    pub fn voxels_mut(&mut self) -> &mut [f32] {
        &mut self.voxels
    }

    pub fn get(&self, [x, y, z]: [usize; 3]) -> Option<f32> {
        let [width, height, depth] = self.shape;
        if x >= width || y >= height || z >= depth {
            return None;
        }
        self.voxels.get(x + width * (y + height * z)).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checked_shape_and_index() {
        for invalid in [[0, 1, 1], [1, usize::MAX, 2], [2048, 2048, 2048]] {
            assert_eq!(voxel_count(invalid), Err(Error::Dimensions));
        }
        assert!(matches!(Volume::new([1, 1, 1], vec![]), Err(Error::Length)));
        let v = Volume::new([2, 3, 2], (0..12).map(|i| i as f32).collect()).unwrap();
        assert_eq!(v.get([1, 1, 1]), Some(9.));
        assert_eq!(v.get([2, 0, 0]), None);
        assert_eq!(v.get([0, 0, usize::MAX]), None);
    }
}
