//! Statistics, intensity transforms, and comparison on matching voxel grids.
use crate::ProcessError;
use mri_core::Volume;

/// Summary of the selected voxels. Standard deviation uses the population denominator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionStats {
    pub count: usize,
    pub min: f32,
    pub max: f32,
    pub mean: f64,
    pub std_dev: f64,
}

/// Incremental population statistics for a sequence of finite samples.
#[derive(Default)]
pub struct RunningStats {
    count: usize,
    min: f32,
    max: f32,
    mean: f64,
    m2: f64,
}

impl RunningStats {
    /// Reject nonfinite samples without changing the accumulator.
    pub fn push(&mut self, v: f32) -> Result<(), ProcessError> {
        if !v.is_finite() {
            return Err(ProcessError::NonFinite);
        }
        if self.count == 0 {
            self.min = v;
            self.max = v;
        }
        self.count += 1;
        self.min = self.min.min(v);
        self.max = self.max.max(v);
        // Welford's online variance avoids subtracting two large, similar sums.
        let delta = f64::from(v) - self.mean;
        self.mean += delta / self.count as f64;
        self.m2 += delta * (f64::from(v) - self.mean);
        Ok(())
    }

    pub fn summary(&self) -> Result<RegionStats, ProcessError> {
        if self.count == 0 {
            return Err(ProcessError::EmptyRegion);
        }
        Ok(RegionStats {
            count: self.count,
            min: self.min,
            max: self.max,
            mean: self.mean,
            std_dev: (self.m2 / self.count as f64).sqrt(),
        })
    }
}

/// A binary mask selects voxels equal to one. Never silently resample a mask.
pub fn check_mask(image: &Volume, mask: &Volume) -> Result<(), ProcessError> {
    if image.shape() != mask.shape() || image.geometry != mask.geometry {
        return Err(ProcessError::GridMismatch);
    }
    check_binary(mask)
}

pub(crate) fn check_binary(mask: &Volume) -> Result<(), ProcessError> {
    if mask.voxels().iter().all(|&v| v == 0. || v == 1.) {
        Ok(())
    } else {
        Err(ProcessError::InvalidMask)
    }
}

fn selected(mask: Option<&Volume>, index: usize) -> bool {
    mask.is_none_or(|m| m.voxels()[index] == 1.)
}

/// Compute statistics for the whole image or the foreground of an exact-grid mask.
/// Nonfinite intensities are rejected, including those outside the mask.
pub fn region_stats(image: &Volume, mask: Option<&Volume>) -> Result<RegionStats, ProcessError> {
    if let Some(m) = mask {
        check_mask(image, m)?;
    }
    let mut stats = RunningStats::default();
    for (i, &v) in image.voxels().iter().enumerate() {
        if selected(mask, i) {
            stats.push(v)?;
        } else if !v.is_finite() {
            return Err(ProcessError::NonFinite);
        }
    }
    stats.summary()
}

/// How to fit an intensity transform to a region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Normalization {
    MinMax,
    /// Linearly interpolated percentile ranks in [0, 100], with clipping to [0, 1].
    Percentiles {
        low: f64,
        high: f64,
    },
    /// Subtract the population mean and divide by the population standard deviation.
    ZScore,
}

/// Parameters fitted before transforming the image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    Range { low: f64, high: f64 },
    ZScore { mean: f64, std_dev: f64 },
}

// Select two neighbouring order statistics in linear time without sorting the volume.
fn percentile(sample: &mut [f32], p: f64) -> f64 {
    let rank = (p / 100.) * (sample.len() - 1) as f64;
    let (_, value, right) = sample.select_nth_unstable_by(rank as usize, f32::total_cmp);
    let lower = f64::from(*value);
    if rank.fract() == 0. {
        return lower;
    }
    let upper = right.iter().copied().fold(f32::INFINITY, f32::min);
    lower + (f64::from(upper) - lower) * rank.fract()
}

/// Fit and apply a transform in place, setting voxels outside the mask to zero.
/// Returns the fitted parameters. All checks precede mutation. Constant min–max
/// input becomes zero. Undefined z-scores and collapsed percentile ranges fail.
pub fn normalize_with(
    image: &mut Volume,
    mask: Option<&Volume>,
    method: Normalization,
) -> Result<Fit, ProcessError> {
    let stats = region_stats(image, mask)?;
    let fit = match method {
        Normalization::MinMax => Fit::Range {
            low: f64::from(stats.min),
            high: f64::from(stats.max),
        },
        Normalization::ZScore => {
            if stats.std_dev == 0. {
                return Err(ProcessError::ZeroVariance);
            }
            Fit::ZScore {
                mean: stats.mean,
                std_dev: stats.std_dev,
            }
        }
        Normalization::Percentiles { low, high } => {
            if !(0. <= low && low < high && high <= 100.) {
                return Err(ProcessError::Percentiles);
            }
            let mut sample = Vec::with_capacity(stats.count);
            sample.extend(
                image
                    .voxels()
                    .iter()
                    .enumerate()
                    .filter_map(|(i, &v)| selected(mask, i).then_some(v)),
            );
            let low = percentile(&mut sample, low);
            let high = percentile(&mut sample, high);
            if high <= low {
                return Err(ProcessError::CollapsedRange);
            }
            Fit::Range { low, high }
        }
    };
    for (i, value) in image.voxels_mut().iter_mut().enumerate() {
        let v = f64::from(*value);
        *value = if !selected(mask, i) {
            0.
        } else {
            match fit {
                Fit::Range { low, high } if low == high => 0.,
                Fit::Range { low, high } => ((v - low) / (high - low)).clamp(0., 1.) as f32,
                Fit::ZScore { mean, std_dev } => ((v - mean) / std_dev) as f32,
            }
        };
    }
    Ok(fit)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Overlap {
    pub first: usize,
    pub second: usize,
    pub intersection: usize,
    pub union: usize,
    pub dice: f64,
    pub jaccard: f64,
}

/// Compare two binary masks with identical dimensions and geometry.
/// Two empty masks have no defined overlap and return an error.
pub fn overlap(a: &Volume, b: &Volume) -> Result<Overlap, ProcessError> {
    check_mask(a, b)?;
    check_binary(a)?;
    let (mut first, mut second, mut intersection) = (0, 0, 0);
    for (&x, &y) in a.voxels().iter().zip(b.voxels()) {
        first += usize::from(x == 1.);
        second += usize::from(y == 1.);
        intersection += usize::from(x == 1. && y == 1.);
    }
    let union = first + second - intersection;
    if union == 0 {
        return Err(ProcessError::EmptyRegion);
    }
    Ok(Overlap {
        first,
        second,
        intersection,
        union,
        dice: 2. * intersection as f64 / (first + second) as f64,
        jaccard: intersection as f64 / union as f64,
    })
}
