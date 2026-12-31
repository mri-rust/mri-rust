//! Intensity statistics, normalization and masking for MRI volumes.
use mri_core::{Error, Volume};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stats {
    pub min: f32,
    pub max: f32,
    pub mean: f64,
}

/// Reject nonfinite data before any in-place operation.
pub fn stats(volume: &Volume) -> Result<Stats, Error> {
    let (mut min, mut max, mut sum) = (f32::INFINITY, f32::NEG_INFINITY, 0_f64);
    for &value in volume.voxels() {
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
        mean: sum / volume.voxels().len() as f64,
    })
}

/// Linearly scale to [0, 1]. Constant images become all zeros.
pub fn normalize(volume: &mut Volume) -> Result<(), Error> {
    let Stats { min, max, .. } = stats(volume)?;
    let range = f64::from(max) - f64::from(min);
    if range == 0. {
        volume.voxels_mut().fill(0.);
    } else {
        for value in volume.voxels_mut() {
            *value = ((f64::from(*value) - f64::from(min)) / range) as f32;
        }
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
