//! A bounded series of spatial volumes, with time as the slowest axis.
use crate::{Error, Geometry, MAX_VOXELS, Volume, voxel_count};

/// NIfTI fourth-axis spacing, offset and temporal unit bits. Units zero means unknown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timing {
    pub step: f32,
    pub offset: f32,
    pub units: u8,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            step: 1.,
            offset: 0.,
            units: 0,
        }
    }
}

impl Timing {
    fn seconds(self, value: f32) -> Option<f64> {
        let divisor = match self.units {
            8 => 1.,
            16 => 1_000.,
            24 => 1_000_000.,
            _ => return None,
        };
        value.is_finite().then_some(f64::from(value) / divisor)
    }

    /// Positive spacing in seconds. Frequency and unknown units have no time scale.
    pub fn interval_seconds(self) -> Option<f64> {
        self.seconds(self.step).filter(|step| *step > 0.)
    }

    /// Time of frame zero in seconds, including negative offsets when present.
    pub fn offset_seconds(self) -> Option<f64> {
        self.seconds(self.offset)
    }
}

pub fn series_count([w, h, d, t]: [usize; 4]) -> Result<usize, Error> {
    if !(1..=32767).contains(&t) {
        return Err(Error::Dimensions);
    }
    voxel_count([w, h, d])?
        .checked_mul(t)
        .filter(|n| *n <= MAX_VOXELS)
        .ok_or(Error::Dimensions)
}

#[derive(Clone, PartialEq)]
pub struct Series {
    shape: [usize; 4],
    voxels: Vec<f32>,
    pub geometry: Geometry,
    pub timing: Timing,
}

impl Series {
    pub fn new(shape: [usize; 4], values: Vec<f32>) -> Result<Self, Error> {
        if series_count(shape)? != values.len() {
            return Err(Error::Length);
        }
        Ok(Self {
            shape,
            voxels: values,
            geometry: Geometry::default(),
            timing: Timing::default(),
        })
    }
    pub fn shape(&self) -> [usize; 4] {
        self.shape
    }
    pub fn voxels(&self) -> &[f32] {
        &self.voxels
    }
    pub fn voxels_mut(&mut self) -> &mut [f32] {
        &mut self.voxels
    }
    /// Borrow one frame without allocating. Indices start at zero.
    pub fn frame(&self, index: usize) -> Option<&[f32]> {
        if index >= self.shape[3] {
            return None;
        }
        let n = self.voxels.len() / self.shape[3];
        Some(&self.voxels[index * n..(index + 1) * n])
    }
    /// Extract one voxel's signal in frame order.
    pub fn signal(&self, [x, y, z]: [usize; 3]) -> Option<Vec<f32>> {
        let [w, h, d, _] = self.shape;
        if x >= w || y >= h || z >= d {
            return None;
        }
        let index = x + w * (y + h * z);
        Some(
            self.voxels
                .chunks_exact(w * h * d)
                .map(|v| v[index])
                .collect(),
        )
    }
    pub fn volume(&self, index: usize) -> Option<Volume> {
        let [w, h, d, _] = self.shape;
        let mut volume = Volume::new([w, h, d], self.frame(index)?.to_vec()).ok()?;
        volume.geometry = self.geometry.clone();
        Some(volume)
    }
}
#[cfg(test)]
mod tests {
    use super::Timing;

    #[test]
    fn only_valid_time_intervals_have_a_duration() {
        for (units, step) in [(8, 0.5), (16, 500.), (24, 500_000.)] {
            let timing = Timing {
                step,
                units,
                offset: -step,
            };
            assert_eq!(timing.interval_seconds(), Some(0.5));
            assert_eq!(timing.offset_seconds(), Some(-0.5));
        }
        for units in [0, 32, 40, 48, 56] {
            let timing = Timing {
                units,
                ..Timing::default()
            };
            assert_eq!(timing.interval_seconds(), None);
            assert_eq!(timing.offset_seconds(), None);
        }
        for step in [0., -1., f32::INFINITY, f32::NAN] {
            let timing = Timing {
                step,
                units: 8,
                offset: f32::NAN,
            };
            assert_eq!(timing.interval_seconds(), None);
            assert_eq!(timing.offset_seconds(), None);
        }
    }
}
