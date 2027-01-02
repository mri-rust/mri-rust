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

/// Summary of a single voxel's scaled intensities across all frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SignalStats {
    pub min: f32,
    pub max: f32,
    /// First zero-based frame at the minimum intensity.
    pub min_frame: usize,
    /// First zero-based frame at the maximum intensity.
    pub max_frame: usize,
    pub mean: f64,
    /// Population standard deviation.
    pub std_dev: f64,
    /// Mean divided by the population standard deviation, undefined for a flat signal.
    pub tsnr: Option<f64>,
}

/// Summarize a nonempty finite time course, such as `Series::signal`.
/// Keep the sign of the mean when reporting temporal signal-to-noise.
pub fn signal_stats(samples: &[f32]) -> Result<SignalStats, Error> {
    let Stats { min, max, mean } = sample_stats(samples)?;
    let (mut min_frame, mut max_frame) = (0, 0);
    let mut squared_deviations = 0.;
    for (index, &value) in samples.iter().enumerate() {
        if value < samples[min_frame] {
            min_frame = index;
        }
        if value > samples[max_frame] {
            max_frame = index;
        }
        squared_deviations += (f64::from(value) - mean).powi(2);
    }
    let std_dev = (squared_deviations / samples.len() as f64).sqrt();
    Ok(SignalStats {
        min,
        max,
        min_frame,
        max_frame,
        mean,
        std_dev,
        tsnr: if std_dev > 0. {
            Some(mean / std_dev)
        } else {
            None
        },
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
    fn signal_summary_uses_all_frames_and_preserves_sign() {
        let s = signal_stats(&[-5., -1., -5., -1.]).unwrap();
        assert_eq!((s.min_frame, s.max_frame), (0, 1));
        assert_eq!(
            (s.min, s.max, s.mean, s.std_dev, s.tsnr),
            (-5., -1., -3., 2., Some(-1.5))
        );
        let extremes = signal_stats(&[f32::MIN, f32::MAX]).unwrap();
        assert_eq!(extremes.std_dev, f64::from(f32::MAX));
        assert_eq!(extremes.tsnr, Some(0.));
        assert_eq!(signal_stats(&[-1.]).unwrap().tsnr, None);
        assert_eq!(signal_stats(&[5.; 32]).unwrap().tsnr, None);
        assert_eq!(signal_stats(&[]), Err(Error::Length));
        assert_eq!(signal_stats(&[0., f32::NAN]), Err(Error::NonFinite));
    }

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
pub use resample::{Interpolation, WorldLookup, resample};
pub use spatial::{
    SpatialForm, SpatialInfo, spatial_info, voxel_affine_mm, voxel_to_world, world_to_voxel,
};
mod region;
mod roi;
pub use roi::{VoxelBox, voxel_volume_mm3};
mod smooth;
mod temporal;
pub use temporal::{TemporalMap, TemporalStatistic};

pub use region::{
    Fit, Normalization, Overlap, RegionStats, RunningStats, check_mask, normalize_with, overlap,
    region_stats,
};
pub use smooth::{smooth, spacing_mm};

/// Errors for operations with region, grid or physical scale constraints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProcessError {
    GridMismatch,
    InvalidMask,
    EmptyRegion,
    RegionBounds,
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
            Self::RegionBounds => "region corners must be zero-based indices within the image",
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
