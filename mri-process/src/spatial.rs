//! Shared coordinate mapping for inspection and sampling.
use crate::ProcessError;
use mri_core::Geometry;
use nalgebra::{Matrix3, Matrix4, Quaternion, UnitQuaternion, Vector3, Vector4};

/// The active NIfTI transform. A coded sform takes precedence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpatialForm {
    Sform,
    Qform,
}

fn selected(g: &Geometry) -> Result<SpatialForm, ProcessError> {
    if g.sform_code > 0 {
        Ok(SpatialForm::Sform)
    } else if g.qform_code > 0 {
        Ok(SpatialForm::Qform)
    } else {
        Err(ProcessError::Transform)
    }
}

pub(super) fn affine(g: &Geometry) -> Result<Matrix4<f64>, ProcessError> {
    matrix(g, selected(g)?)
}

fn matrix(g: &Geometry, source: SpatialForm) -> Result<Matrix4<f64>, ProcessError> {
    let unit = match g.units {
        1 => 1000.,
        2 => 1.,
        3 => 0.001,
        _ => return Err(ProcessError::Units),
    };
    let mut result = Matrix4::identity();
    if source == SpatialForm::Sform {
        for i in 0..3 {
            for j in 0..4 {
                result[(i, j)] = f64::from(g.affine[i][j]) * unit;
            }
        }
    } else {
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

/// Rows of the active voxel-to-RAS transform in millimetres.
/// Multiply each row by [i, j, k, 1] to obtain the corresponding coordinate.
pub fn voxel_affine_mm(g: &Geometry) -> Result<[[f64; 4]; 3], ProcessError> {
    let matrix = affine(g)?;
    Ok(std::array::from_fn(|r| {
        std::array::from_fn(|c| matrix[(r, c)])
    }))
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

pub(super) fn transform(matrix: &Matrix4<f64>, p: [f64; 3]) -> Result<[f64; 3], ProcessError> {
    let v = matrix * Vector4::new(p[0], p[1], p[2], 1.);
    if !v.iter().all(|n| n.is_finite()) {
        return Err(ProcessError::Transform);
    }
    Ok([v.x, v.y, v.z])
}

/// Spatial properties of the selected transform in millimetres.
#[derive(Clone, Debug, PartialEq)]
pub struct SpatialInfo {
    pub source: SpatialForm,
    /// Position of voxel centre [0, 0, 0].
    pub origin_mm: [f64; 3],
    /// Length of a one-index step on each voxel axis.
    pub spacing_mm: [f64; 3],
    /// Unit vectors in right, anterior, superior order for increasing i, j and k.
    pub directions: [[f64; 3]; 3],
    /// Angle to the nearest cardinal direction for each voxel axis.
    pub obliquity_deg: [f64; 3],
    /// Largest separation at the eight corner voxel centres if both forms are usable.
    pub max_corner_difference_mm: Option<f64>,
}

impl SpatialInfo {
    /// Dominant anatomical directions, e.g. RAS. Omit ambiguous assignments
    /// when an axis is tied or two voxel axes share a dominant world axis.
    pub fn orientation(&self) -> Option<String> {
        let mut label = String::new();
        let mut used = [false; 3];
        for axis in self.directions {
            let largest = axis.into_iter().map(f64::abs).fold(0., f64::max);
            let mut candidates = (0..3).filter(|&i| largest - axis[i].abs() <= 1e-6);
            let i = candidates.next()?;
            if candidates.next().is_some() || used[i] {
                return None;
            }
            used[i] = true;
            label.push(if axis[i] > 0. {
                ['R', 'A', 'S'][i]
            } else {
                ['L', 'P', 'I'][i]
            });
        }
        Some(label)
    }
}

/// Inspect the transform used for resampling. A difference can be intentional
/// when the qform and sform describe different reference spaces.
///
/// ```
/// use mri_core::Geometry;
/// use mri_process::{spatial_info, voxel_to_world};
///
/// let grid = Geometry {
///     affine: [[0., -2., 0., 8.], [1.5, 0., 0., -6.], [0., 0., 3., -9.]],
///     ..Geometry::default()
/// };
/// let info = spatial_info(&grid, [8, 8, 6])?;
/// assert_eq!(info.orientation().as_deref(), Some("ALS"));
/// assert_eq!(info.spacing_mm, [1.5, 2., 3.]);
/// assert_eq!(voxel_to_world(&grid, [4., 2., 3.])?, [4., 0., 0.]);
/// # Ok::<(), mri_process::ProcessError>(())
/// ```
pub fn spatial_info(g: &Geometry, shape: [usize; 3]) -> Result<SpatialInfo, ProcessError> {
    if shape.contains(&0) {
        return Err(ProcessError::Transform);
    }
    let source = selected(g)?;
    let active = matrix(g, source)?;
    let linear = active.fixed_view::<3, 3>(0, 0);
    let spacing_mm = [0, 1, 2].map(|i| linear.column(i).norm());
    let directions: [[f64; 3]; 3] = [0, 1, 2].map(|i| (linear.column(i) / spacing_mm[i]).into());
    let obliquity_deg = directions.map(|axis| {
        let cosine = axis.into_iter().map(f64::abs).fold(0., f64::max);
        cosine.min(1.).acos().to_degrees()
    });
    let max_corner_difference_mm = if source == SpatialForm::Sform && g.qform_code > 0 {
        matrix(g, SpatialForm::Qform).ok().map(|q| {
            let delta = active - q;
            let [i, j, k] = shape.map(|n| (n - 1) as f64);
            let mut max = 0_f64;
            for x in [0., i] {
                for y in [0., j] {
                    for z in [0., k] {
                        max = max.max((delta * Vector4::new(x, y, z, 1.)).norm());
                    }
                }
            }
            max
        })
    } else {
        None
    };
    Ok(SpatialInfo {
        source,
        origin_mm: transform(&active, [0.; 3])?,
        spacing_mm,
        directions,
        obliquity_deg,
        max_corner_difference_mm,
    })
}
