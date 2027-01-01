//! Resample on a reference image grid without estimating a registration.
use crate::{
    ProcessError,
    spatial::{affine, transform},
};
use mri_core::Volume;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpolation {
    Nearest,
    Linear,
}

fn sample(image: &Volume, mut p: [f64; 3], method: Interpolation) -> f32 {
    let shape = image.shape();
    for axis in 0..3 {
        let max = (shape[axis] - 1) as f64;
        // Avoid losing edge voxels to floating-point noise in the inverse.
        if p[axis] < -1e-7 || p[axis] > max + 1e-7 {
            return 0.;
        }
        p[axis] = p[axis].clamp(0., max);
    }
    let [w, h, _] = shape;
    let at = |[x, y, z]: [usize; 3]| image.voxels()[x + w * (y + h * z)];
    if method == Interpolation::Nearest {
        // The affine product can put an exact half just below the tie.
        return at(p.map(|v| (v + 16. * f64::EPSILON * v.max(1.)).round() as usize));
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
