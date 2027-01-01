//! Optional N4 gain estimation via a local SimpleITK interpreter.
use crate::{ProcessError, region::check_mask, smooth::spacing_mm};
use mri_core::Volume;
use std::{
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
};

/// Estimate a positive multiplicative field with SimpleITK N4. The mask
/// must select positive samples. Without one, use all strictly positive voxels.
/// The interpreter receives only voxel buffers, dimensions, and axis lengths.
pub fn n4_field(
    image: &Volume,
    mask: Option<&Volume>,
    python: &Path,
) -> Result<Volume, ProcessError> {
    let spacing = spacing_mm(&image.geometry)?;
    if image.shape().contains(&1) {
        return Err(ProcessError::N4Shape);
    }
    if let Some(mask) = mask {
        check_mask(image, mask)?;
    }
    let mut selection = Vec::with_capacity(image.voxels().len());
    for (i, &v) in image.voxels().iter().enumerate() {
        if !v.is_finite() {
            return Err(ProcessError::NonFinite);
        }
        let include = mask.map_or(v > 0., |m| m.voxels()[i] == 1.);
        if include && v <= 0. {
            return Err(ProcessError::NonPositive);
        }
        selection.push(u8::from(include));
    }
    if !selection.contains(&1) {
        return Err(ProcessError::EmptyRegion);
    }
    let mut child = Command::new(python)
        .args(["-I", "-c", include_str!("n4.py")])
        .args(image.shape().map(|n| n.to_string()))
        .args(spacing.map(|n| n.to_string()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|_| ProcessError::N4Backend)?;
    let mut field = image.clone();
    let transfer = (|| -> std::io::Result<()> {
        let mut input = child
            .stdin
            .take()
            .ok_or_else(|| std::io::Error::other("missing pipe"))?;
        input.write_all(bytemuck::cast_slice(image.voxels()))?;
        input.write_all(&selection)?;
        drop(input);
        let mut output = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("missing pipe"))?;
        output.read_exact(bytemuck::cast_slice_mut(field.voxels_mut()))?;
        if output.read(&mut [0])? != 0 {
            return Err(std::io::Error::other("unexpected field data"));
        }
        Ok(())
    })();
    if transfer.is_err() {
        let _ = child.kill();
    }
    let status = child.wait().map_err(|_| ProcessError::N4Backend)?;
    if transfer.is_err() || !status.success() {
        return Err(ProcessError::N4Backend);
    }
    if !field.voxels().iter().all(|v| v.is_finite() && *v > 0.) {
        return Err(ProcessError::NonPositive);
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
