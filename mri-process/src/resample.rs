//! Resample on a reference image grid without estimating a registration.
use crate::{
    ProcessError,
    spatial::{affine, transform},
};
use mri_core::Volume;
use nalgebra::Matrix4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpolation {
    Nearest,
    Linear,
}

/// Cached mapping for repeated RAS millimetre queries on one image grid.
pub struct WorldLookup {
    inverse: Matrix4<f64>,
    shape: [usize; 3],
}

impl WorldLookup {
    pub fn new(image: &Volume) -> Result<Self, ProcessError> {
        Ok(Self {
            inverse: affine(&image.geometry)?
                .try_inverse()
                .ok_or(ProcessError::Transform)?,
            shape: image.shape(),
        })
    }

    /// The nearest voxel centre, or None outside the source centre bounds.
    /// Half-index ties go to the larger index, as in nearest resampling.
    pub fn nearest(&self, mm: [f64; 3]) -> Result<Option<[usize; 3]>, ProcessError> {
        let p = transform(&self.inverse, mm)?;
        Ok(in_bounds(self.shape, p).map(nearest))
    }
}

fn in_bounds(shape: [usize; 3], mut p: [f64; 3]) -> Option<[f64; 3]> {
    for axis in 0..3 {
        let max = (shape[axis] - 1) as f64;
        // Avoid losing edge voxels to floating-point noise in the inverse.
        if p[axis] < -1e-7 || p[axis] > max + 1e-7 {
            return None;
        }
        p[axis] = p[axis].clamp(0., max);
    }
    Some(p)
}

fn nearest(p: [f64; 3]) -> [usize; 3] {
    // The affine product can put an exact half just below the tie.
    p.map(|v| (v + 16. * f64::EPSILON * v.max(1.)).round() as usize)
}

fn sample(image: &Volume, p: [f64; 3], method: Interpolation) -> f32 {
    let shape = image.shape();
    let Some(p) = in_bounds(shape, p) else {
        return 0.;
    };
    let [w, h, _] = shape;
    let at = |[x, y, z]: [usize; 3]| image.voxels()[x + w * (y + h * z)];
    if method == Interpolation::Nearest {
        return at(nearest(p));
    }
    let lower = p.map(|v| v.floor() as usize);
    let mut sum = 0.;
    for corner in 0..8 {
        let mut weight = 1.;
        let mut q = lower;
        for axis in 0..3 {
            let fraction = p[axis].fract();
            if corner & (1 << axis) == 0 {
                weight *= 1. - fraction;
            } else {
                weight *= fraction;
                q[axis] = (q[axis] + 1).min(shape[axis] - 1);
            }
        }
        sum += weight * f64::from(at(q));
    }
    sum as f32
}

/// Sample an already aligned image onto the reference grid. Values outside
/// the source voxel-centre range are zero. Choose nearest for labels.
pub fn resample(
    image: &Volume,
    reference: &Volume,
    method: Interpolation,
) -> Result<Volume, ProcessError> {
    if !image.voxels().iter().all(|v| v.is_finite()) {
        return Err(ProcessError::NonFinite);
    }
    let mapping = affine(&image.geometry)?
        .try_inverse()
        .ok_or(ProcessError::Transform)?
        * affine(&reference.geometry)?;
    let mut out = reference.clone();
    let [w, h, _] = out.shape();
    for (i, v) in out.voxels_mut().iter_mut().enumerate() {
        let p = transform(
            &mapping,
            [(i % w) as f64, (i / w % h) as f64, (i / (w * h)) as f64],
        )?;
        *v = sample(image, p, method);
    }
    Ok(out)
}
