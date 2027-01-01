//! Separable Gaussian filtering in physical units.
use crate::ProcessError;
use mri_core::{Geometry, Volume};

/// Use the sform axis lengths if present, otherwise the header spacing.
/// A sheared grid requires a non-separable filter for an isotropic physical blur.
pub(crate) fn spacing_mm(g: &Geometry) -> Result<[f64; 3], ProcessError> {
    let scale = match g.units {
        1 => 1000.,
        2 => 1.,
        3 => 0.001,
        _ => return Err(ProcessError::Units),
    };
    let mut spacing = g.spacing.map(f64::from);
    if g.sform_code > 0 {
        let dot = |i: usize, j: usize| {
            g.affine
                .iter()
                .map(|row| f64::from(row[i]) * f64::from(row[j]))
                .sum::<f64>()
        };
        spacing = [0, 1, 2].map(|i| dot(i, i).sqrt());
        for (i, j) in [(0, 1), (1, 2), (0, 2)] {
            if dot(i, j).abs() > 1e-5 * spacing[i] * spacing[j] {
                return Err(ProcessError::Shear);
            }
        }
    }
    if !spacing.iter().all(|d| d.is_finite() && *d > 0.) {
        return Err(ProcessError::Spacing);
    }
    Ok(spacing.map(|d| d * scale))
}

fn kernel(sigma: f64) -> Result<Vec<f64>, ProcessError> {
    let radius = (4. * sigma).round();
    if radius > 128. {
        return Err(ProcessError::KernelSize);
    }
    if radius == 0. {
        return Ok(vec![1.]);
    }
    let r = radius as i32;
    let mut weights: Vec<_> = (-r..=r)
        .map(|i| (-0.5 * (f64::from(i) / sigma).powi(2)).exp())
        .collect();
    let sum = weights.iter().sum::<f64>();
    for w in &mut weights {
        *w /= sum;
    }
    Ok(weights)
}

// Mirror the nearest edge sample as well as the interior, including on short axes.
fn filter_axis(values: &mut [f32], length: usize, stride: usize, weights: &[f64]) {
    if length == 1 || weights.len() == 1 {
        return;
    }
    let radius = weights.len() / 2;
    let mut line = vec![0.; length + 2 * radius];
    let period = 2 * length;
    for slab in values.chunks_exact_mut(length * stride) {
        for offset in 0..stride {
            for (i, sample) in line.iter_mut().enumerate() {
                let j = (i + period - radius % period) % period;
                let index = j.min(period - 1 - j);
                *sample = f64::from(slab[offset + index * stride]);
            }
            for (i, window) in line.windows(weights.len()).enumerate() {
                slab[offset + i * stride] =
                    window.iter().zip(weights).map(|(v, w)| v * w).sum::<f64>() as f32;
            }
        }
    }
}

/// Apply an isotropic Gaussian blur to a continuous-valued image. Width is
/// full width at half maximum (FWHM) in millimetres. Uses reflected boundaries,
/// a four-sigma radius and one line of scratch space. Do not use on labels.
pub fn smooth(image: &mut Volume, fwhm_mm: f64) -> Result<(), ProcessError> {
    if !fwhm_mm.is_finite() || fwhm_mm <= 0. {
        return Err(ProcessError::Width);
    }
    let spacing = spacing_mm(&image.geometry)?;
    let sigma = fwhm_mm / (8. * std::f64::consts::LN_2).sqrt();
    let shape = image.shape();
    let [x, y, z] = [0, 1, 2].map(|axis| {
        if shape[axis] == 1 {
            Ok(vec![1.])
        } else {
            kernel(sigma / spacing[axis])
        }
    });
    let kernels = [x?, y?, z?];
    if !image.voxels().iter().all(|v| v.is_finite()) {
        return Err(ProcessError::NonFinite);
    }
    let mut stride = 1;
    for (length, weights) in shape.into_iter().zip(kernels) {
        filter_axis(image.voxels_mut(), length, stride, &weights);
        stride *= length;
    }
    Ok(())
}
