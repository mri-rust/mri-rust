//! Resample on a reference image grid without estimating a registration.
use crate::ProcessError;
use mri_core::{Geometry, Volume};
use nalgebra::{Matrix3, Matrix4, Quaternion, UnitQuaternion, Vector3, Vector4};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpolation {
    Nearest,
    Linear,
}

/// Convert voxel centres to world coordinates in millimetres. Prefer the
/// sform, then the qform. Reject missing or unusable transforms.
fn affine(g: &Geometry) -> Result<Matrix4<f64>, ProcessError> {
    let unit = match g.units {
        1 => 1000.,
        2 => 1.,
        3 => 0.001,
        _ => return Err(ProcessError::Units),
    };
    let mut result = Matrix4::identity();
    if g.sform_code > 0 {
        for i in 0..3 {
            for j in 0..4 {
                result[(i, j)] = f64::from(g.affine[i][j]) * unit;
            }
        }
    } else if g.qform_code > 0 {
        let [b, c, d] = g.quaternion.map(f64::from);
        let residual = 1. - b * b - c * c - d * d;
        if residual < -1e-6
            || !g.spacing.iter().all(|s| s.is_finite() && *s > 0.)
            || !matches!(g.qfac, -1. | 0. | 1.)
        {
            return Err(ProcessError::Transform);
        }
        let rotation =
            UnitQuaternion::new_normalize(Quaternion::new(residual.max(0.).sqrt(), b, c, d));
        let [dx, dy, dz] = g.spacing.map(f64::from);
        let sign = if g.qfac < 0. { -1. } else { 1. };
        let linear = rotation.to_rotation_matrix().into_inner()
            * Matrix3::from_diagonal(&Vector3::new(dx, dy, dz * sign));
        for i in 0..3 {
            for j in 0..3 {
                result[(i, j)] = linear[(i, j)] * unit;
            }
            result[(i, 3)] = f64::from(g.offset[i]) * unit;
        }
    } else {
        return Err(ProcessError::Transform);
    }
    if !result.iter().all(|n| n.is_finite()) {
        return Err(ProcessError::Transform);
    }
    let linear = result.fixed_view::<3, 3>(0, 0);
    let scale = linear.column_iter().map(|v| v.norm()).product::<f64>();
    if linear.determinant().abs() <= 1e-10 * scale {
        return Err(ProcessError::Transform);
    }
    Ok(result)
}

/// Map a fractional voxel index into millimetres.
pub fn voxel_to_world(g: &Geometry, ijk: [f64; 3]) -> Result<[f64; 3], ProcessError> {
    transform(&affine(g)?, ijk)
}

/// Map millimetres to fractional voxel indices, without rounding or clipping.
pub fn world_to_voxel(g: &Geometry, mm: [f64; 3]) -> Result<[f64; 3], ProcessError> {
    transform(
        &affine(g)?.try_inverse().ok_or(ProcessError::Transform)?,
        mm,
    )
}

fn transform(matrix: &Matrix4<f64>, p: [f64; 3]) -> Result<[f64; 3], ProcessError> {
    let v = matrix * Vector4::new(p[0], p[1], p[2], 1.);
    if !v.iter().all(|n| n.is_finite()) {
        return Err(ProcessError::Transform);
    }
    Ok([v.x, v.y, v.z])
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
