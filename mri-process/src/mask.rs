//! Explicit operations on binary masks.
use crate::{ProcessError, region::check_binary, smooth::spacing_mm};
use mri_core::Volume;

/// Summary of the original six-connected foreground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Components {
    pub count: usize,
    pub largest: usize,
    pub retained: usize,
}

/// Keep components of at least the requested size. With `largest_only`,
/// ties go to the first component encountered in x-fastest order.
pub fn filter_components(
    mask: &mut Volume,
    min_voxels: usize,
    largest_only: bool,
) -> Result<Components, ProcessError> {
    if min_voxels == 0 {
        return Err(ProcessError::Cleanup);
    }
    check_binary(mask)?;
    let [w, h, d] = mask.shape();
    let values = mask.voxels_mut();
    let mut components = Components {
        count: 0,
        largest: 0,
        retained: 0,
    };
    let mut queue = Vec::new();
    let mut largest = Vec::new();
    for start in 0..values.len() {
        if values[start] != 1. {
            continue;
        }
        components.count += 1;
        queue.clear();
        queue.push(start);
        // A temporary negative value marks visited foreground without a full label buffer.
        values[start] = -1.;
        let mut head = 0;
        while head < queue.len() {
            let i = queue[head];
            head += 1;
            for (coord, length, stride) in
                [(i % w, w, 1), (i / w % h, h, w), (i / (w * h), d, w * h)]
            {
                let mut visit = |n: usize| {
                    if values[n] == 1. {
                        values[n] = -1.;
                        queue.push(n);
                    }
                };
                if coord > 0 {
                    visit(i - stride);
                }
                if coord + 1 < length {
                    visit(i + stride);
                }
            }
        }
        components.largest = components.largest.max(queue.len());
        if largest_only {
            if queue.len() >= min_voxels && queue.len() > largest.len() {
                std::mem::swap(&mut largest, &mut queue);
            }
        } else if queue.len() >= min_voxels {
            components.retained += 1;
        } else {
            for &i in &queue {
                values[i] = 0.;
            }
        }
    }
    if largest_only {
        values.fill(0.);
        components.retained = usize::from(!largest.is_empty());
        for i in largest {
            values[i] = 1.;
        }
    } else {
        for v in values {
            *v = v.abs();
        }
    }
    Ok(components)
}

/// Binary closing with a physical ball. Only in-bounds neighbours participate,
/// so the field-of-view boundary never erodes existing foreground.
pub fn close_mask(mask: &mut Volume, radius_mm: f64) -> Result<(), ProcessError> {
    check_binary(mask)?;
    let spacing = spacing_mm(&mask.geometry)?;
    let [w, h, d] = mask.shape();
    let limits = spacing.map(|s| (radius_mm / s).floor());
    if !radius_mm.is_finite() || radius_mm <= 0. || limits.iter().any(|r| *r > 16.) {
        return Err(ProcessError::Cleanup);
    }
    let [rx, ry, rz] = limits.map(|r| r as isize);
    let mut offsets = Vec::new();
    for z in -rz..=rz {
        for y in -ry..=ry {
            for x in -rx..=rx {
                let distance = (x as f64 * spacing[0])
                    .hypot(y as f64 * spacing[1])
                    .hypot(z as f64 * spacing[2]);
                if distance <= radius_mm {
                    offsets.push([x, y, z]);
                }
            }
        }
    }
    let pass = |src: &[f32], dst: &mut [f32], target: f32| {
        for (i, item) in dst.iter_mut().enumerate() {
            let [x, y, z] = [i % w, i / w % h, i / (w * h)];
            let found = offsets.iter().any(|&[dx, dy, dz]| {
                let (Some(a), Some(b), Some(c)) = (
                    x.checked_add_signed(dx),
                    y.checked_add_signed(dy),
                    z.checked_add_signed(dz),
                ) else {
                    return false;
                };
                a < w && b < h && c < d && src[a + w * (b + h * c)] == target
            });
            *item = if found { target } else { 1. - target };
        }
    };
    let mut dilated = vec![0.; mask.voxels().len()];
    pass(mask.voxels(), &mut dilated, 1.);
    pass(&dilated, mask.voxels_mut(), 0.);
    Ok(())
}
