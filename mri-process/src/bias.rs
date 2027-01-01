//! Multilevel N4 bias estimation on an axis-aligned local ITK grid.
//! See [Tustison et al.](https://doi.org/10.1109/TMI.2010.2046908).
mod histogram;
mod spline;

use crate::{ProcessError, region::check_mask, smooth::spacing_mm};
use itk::{Geometry, Image};
use mri_core::Volume;

/// Fit a positive multiplicative field to the selected positive samples.
/// Without a mask, use all positive voxels. Evaluate the field everywhere,
/// including background. The field has an arbitrary global scale.
pub fn n4_field(image: &Volume, mask: Option<&Volume>) -> Result<Volume, ProcessError> {
    let spacing = spacing_mm(&image.geometry)?;
    let shape = image.shape();
    if shape.contains(&1) {
        return Err(ProcessError::N4Shape);
    }
    if let Some(mask) = mask {
        check_mask(image, mask)?;
    }
    // Fitting depends on distances along the orthogonal axes only. Keep
    // the original NIfTI transforms for output, including handedness.
    let grid = Geometry::new(&shape)
        .and_then(|g| g.with_spacing(&spacing))
        .map_err(|_| ProcessError::Spacing)?;
    let mut log = Image::filled(grid, 0.0_f64).map_err(|_| ProcessError::N4Fit)?;
    let mut selected = Vec::with_capacity(image.voxels().len());
    for (i, &v) in image.voxels().iter().enumerate() {
        if !v.is_finite() {
            return Err(ProcessError::NonFinite);
        }
        let include = mask.map_or(v > 0., |m| m.voxels()[i] == 1.);
        if include {
            if v <= 0. {
                return Err(ProcessError::NonPositive);
            }
            log.data_mut()[i] = f64::from(v).ln();
        }
        selected.push(include);
    }
    if !selected.contains(&true) {
        return Err(ProcessError::EmptyRegion);
    }
    // Subtract each residual on the full grid. Keeping the corrected log
    // image across levels avoids resampling a coarse control lattice.
    for (cells, limit) in [(1, 30), (2, 20), (4, 10)] {
        let lattice = spline::Lattice::new(log.geometry(), cells);
        for _ in 0..limit {
            let Some(map) = histogram::sharpen(log.data(), &selected)? else {
                break;
            };
            let cv = lattice.update(log.data_mut(), &selected, &map)?;
            if cv < 0.001 {
                break;
            }
        }
    }
    let mut field = image.clone();
    for ((v, &value), keep) in field.voxels_mut().iter_mut().zip(log.data()).zip(selected) {
        let original = if keep { f64::from(*v).ln() } else { 0. };
        *v = (original - value).exp() as f32;
        if !v.is_finite() || *v <= 0. {
            return Err(ProcessError::N4Fit);
        }
    }
    Ok(field)
}

/// Divide by a previously estimated multiplicative field on the same grid.
/// Return a corrected image, preserving the original values on failure.
pub fn correct_bias(image: &Volume, field: &Volume) -> Result<Volume, ProcessError> {
    if image.shape() != field.shape() || image.geometry != field.geometry {
        return Err(ProcessError::GridMismatch);
    }
    let mut output = image.clone();
    for (v, &gain) in output.voxels_mut().iter_mut().zip(field.voxels()) {
        if !gain.is_finite() || gain <= 0. {
            return Err(ProcessError::NonPositive);
        }
        *v /= gain;
        if !v.is_finite() {
            return Err(ProcessError::NonFinite);
        }
    }
    Ok(output)
}
