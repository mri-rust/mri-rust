//! Intensity statistics, normalization and masking for MRI volumes.
use mri_core::{Error, Volume};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    pub min: f32,
    pub max: f32,
    pub mean: f64,
}

impl Stats {
    /// Scale a voxel from this volume to [0, 1]. Constant volumes map to zero.
    pub fn normalized(self, value: f32) -> f32 {
        let span = f64::from(self.max) - f64::from(self.min);
        if span == 0. {
            0.
        } else {
            ((f64::from(value) - f64::from(self.min)) / span) as f32
        }
    }
}

/// Reject nonfinite data before any in-place operation.
pub fn stats(volume: &Volume) -> Result<Stats, Error> {
    sample_stats(volume.voxels())
}

/// Statistics over a nonempty, finite sample buffer, including a complete series.
pub fn sample_stats(samples: &[f32]) -> Result<Stats, Error> {
    if samples.is_empty() {
        return Err(Error::Length);
    }
    let (mut min, mut max, mut sum) = (f32::INFINITY, f32::NEG_INFINITY, 0_f64);
    for &value in samples {
        if !value.is_finite() {
            return Err(Error::NonFinite);
        }
        min = min.min(value);
        max = max.max(value);
        sum += f64::from(value);
    }
    Ok(Stats {
        min,
        max,
        mean: sum / samples.len() as f64,
    })
}

/// Linearly scale to [0, 1]. Constant images become all zeros.
pub fn normalize(volume: &mut Volume) -> Result<(), Error> {
    let range = stats(volume)?;
    for value in volume.voxels_mut() {
        *value = range.normalized(*value);
    }
    Ok(())
}

/// Set values at or above the cutoff to one, all others to zero.
pub fn threshold(volume: &mut Volume, cutoff: f32) -> Result<(), Error> {
    if !cutoff.is_finite() || !volume.voxels().iter().all(|v| v.is_finite()) {
        return Err(Error::NonFinite);
    }
    for value in volume.voxels_mut() {
        *value = if *value >= cutoff { 1. } else { 0. };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extremes_and_constant() {
        let mut v = Volume::new([3, 1, 1], vec![f32::MIN, 0., f32::MAX]).unwrap();
        normalize(&mut v).unwrap();
        assert_eq!(v.voxels(), &[0., 0.5, 1.]);
        assert_eq!(stats(&v).unwrap().mean, 0.5);
        threshold(&mut v, 0.5).unwrap();
        assert_eq!(v.voxels(), &[0., 1., 1.]);
        v.voxels_mut().fill(12.);
        normalize(&mut v).unwrap();
        assert_eq!(v.voxels(), &[0.; 3]);
    }

    #[test]
    fn invalid_data_is_never_partially_changed() {
        let mut v = Volume::new([2, 1, 1], vec![3., f32::INFINITY]).unwrap();
        assert_eq!(normalize(&mut v), Err(Error::NonFinite));
        assert_eq!(threshold(&mut v, 1.), Err(Error::NonFinite));
        assert_eq!(v.voxels()[0], 3.);
    }
}

mod mask;
pub use mask::{Components, close_mask, filter_components};
mod diffusion;
pub use diffusion::{Denoised, Gradient, denoise, gradients};
mod bias;
pub use bias::{correct_bias, n4_field};
mod resample;
mod spatial;
pub use resample::{Interpolation, resample};
pub use spatial::{
    SpatialForm, SpatialInfo, spatial_info, voxel_affine_mm, voxel_to_world, world_to_voxel,
};
mod region;
mod smooth;

pub use region::{
    Fit, Normalization, Overlap, RegionStats, check_mask, normalize_with, overlap, region_stats,
};
pub use smooth::{smooth, spacing_mm};

/// Errors for operations with region, grid or physical scale constraints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProcessError {
    GridMismatch,
    InvalidMask,
    EmptyRegion,
    NonFinite,
    Percentiles,
    CollapsedRange,
    ZeroVariance,
    Width,
    Units,
    Spacing,
    Shear,
    KernelSize,
    N4Shape,
    N4Fit,
    NonPositive,
    Cleanup,
    Transform,
    Patch,
    Decomposition,
    Gradients,
}

impl std::fmt::Display for ProcessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::GridMismatch => "images must have identical shape and spatial metadata",
            Self::InvalidMask => "mask voxels must be exactly zero or one",
            Self::EmptyRegion => "no foreground voxels selected",
            Self::NonFinite => "image intensities must be finite",
            Self::Percentiles => "percentiles must satisfy 0 <= low < high <= 100",
            Self::CollapsedRange => "selected percentiles have the same intensity",
            Self::ZeroVariance => "z-scores require nonzero variance",
            Self::Width => "FWHM must be positive and finite",
            Self::Units => "operation requires known spatial units",
            Self::Spacing => "operation requires positive finite axis lengths",
            Self::Shear => "operation requires orthogonal voxel axes",
            Self::N4Shape => "N4 needs at least two samples on each axis",
            Self::N4Fit => "could not estimate a finite N4 bias field",
            Self::NonPositive => "N4 foreground and gain values must be finite and strictly positive",
            Self::Cleanup => "select a component filter or a positive closing radius (maximum 16 voxels per axis)",
            Self::Transform => "missing, invalid or singular spatial transform",
            Self::Patch => "MP-PCA needs 4 to 256 frames, an odd patch width of 3 to 11 and more patch samples than frames",
            Self::Decomposition => "could not compute the local PCA decomposition",
            Self::Gradients => "expected one nonnegative b-value and one valid gradient per frame in FSL format",
            Self::KernelSize => "Gaussian radius exceeds 128 voxels, reduce FWHM",
        })
    }
}
impl std::error::Error for ProcessError {}
