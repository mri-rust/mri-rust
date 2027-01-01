//! Local MP-PCA for unfiltered diffusion-weighted series.
//! Uses the original (Exp1) aspect ratio with spatial mean removal.
//! See Veraart et al., NeuroImage 142 (2016), doi:10.1016/j.neuroimage.2016.08.016.
use crate::ProcessError;
use mri_core::{Series, Volume};
use nalgebra::{DMatrix, SymmetricEigen};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient {
    pub b_value: f64,
    pub direction: [f64; 3],
}

/// Validate a single b-value row and three FSL b-vector rows in frame order.
/// Low-b acquisitions (up to 50 s/mm²) may have a zero vector.
pub fn gradients(bvals: &str, bvecs: &str, frames: usize) -> Result<Vec<Gradient>, ProcessError> {
    fn rows(text: &str, frames: usize) -> Result<Vec<Vec<f64>>, ProcessError> {
        text.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|line| {
                let row = line
                    .split_whitespace()
                    .map(|v| v.parse::<f64>().map_err(|_| ProcessError::Gradients))
                    .collect::<Result<Vec<_>, _>>()?;
                if row.len() != frames || !row.iter().all(|v| v.is_finite()) {
                    return Err(ProcessError::Gradients);
                }
                Ok(row)
            })
            .collect()
    }
    let b = rows(bvals, frames)?;
    let vectors = rows(bvecs, frames)?;
    if b.len() != 1 || vectors.len() != 3 || frames == 0 {
        return Err(ProcessError::Gradients);
    }
    (0..frames)
        .map(|i| {
            let b_value = b[0][i];
            let direction = [vectors[0][i], vectors[1][i], vectors[2][i]];
            let norm = direction[0].hypot(direction[1]).hypot(direction[2]);
            if b_value < 0. || !((norm - 1.).abs() <= 0.001 || (b_value <= 50. && norm == 0.)) {
                return Err(ProcessError::Gradients);
            }
            Ok(Gradient { b_value, direction })
        })
        .collect()
}

/// Denoised data on the original grid and the local noise standard deviation.
pub struct Denoised {
    pub series: Series,
    pub noise: Volume,
}

fn starts(n: usize, width: usize) -> Vec<usize> {
    let last = n - width;
    (0..last).step_by(width / 2).chain([last]).collect()
}

// Each row is an acquisition, each column a spatial sample. Remove the
// per-acquisition spatial mean and estimate noise from the trailing spectrum.
fn project(patch: &mut DMatrix<f64>) -> Result<f64, ProcessError> {
    let m = patch.nrows();
    let n = patch.ncols();
    let means = patch.column_mean();
    for mut column in patch.column_iter_mut() {
        column -= &means;
    }
    let covariance = (&*patch * patch.transpose()) / ((n - 1) as f64);
    let eig = SymmetricEigen::try_new(covariance, f64::EPSILON, 100 * m)
        .ok_or(ProcessError::Decomposition)?;
    let ev = &eig.eigenvalues;
    let mut order: Vec<_> = (0..m).collect();
    order.sort_unstable_by(|&i, &j| ev[i].total_cmp(&ev[j]));
    let eigenvalue = |i: usize| ev[order[i]].max(0.);
    // Sum the small eigenvalues first. Repeatedly subtracting dominant
    // components would lose precision on high-contrast data.
    let mut cumulative = Vec::with_capacity(m);
    let mut sum = 0.;
    for i in 0..m {
        sum += eigenvalue(i);
        cumulative.push(sum);
    }
    let mut k = m;
    // Largest low-eigenvalue subset whose spread fits the MP noise bulk.
    while k > 1 {
        let mp_width = 4. * (k as f64 / (n - 1) as f64).sqrt() * sum / k as f64;
        if eigenvalue(k - 1) - eigenvalue(0) <= mp_width {
            break;
        }
        k -= 1;
        sum = cumulative[k - 1];
    }
    let sigma = (sum / k as f64).sqrt();
    if k == m {
        patch.fill(0.);
    } else {
        let basis = eig.eigenvectors.select_columns(&order[k..]);
        *patch = &basis * (basis.transpose() * &*patch);
    }
    for mut column in patch.column_iter_mut() {
        column += &means;
    }
    Ok(sigma)
}

/// Experimental, real-valued MP-PCA using overlapping cubic patches with
/// equal-weight averaging. Apply before interpolation or spatial smoothing.
/// This estimates Gaussian noise and does not correct magnitude bias.
pub fn denoise(input: &Series, width: usize) -> Result<Denoised, ProcessError> {
    let [w, h, d, frames] = input.shape();
    if !(4..=256).contains(&frames)
        || !(3..=11).contains(&width)
        || width.is_multiple_of(2)
        || width > w.min(h).min(d)
        || width.pow(3) <= frames
    {
        return Err(ProcessError::Patch);
    }
    if !input.voxels().iter().all(|x| x.is_finite()) {
        return Err(ProcessError::NonFinite);
    }
    let size = w * h * d;
    let mut series = input.clone();
    series.voxels_mut().fill(0.);
    let mut noise = Volume::new([w, h, d], vec![0.; size]).map_err(|_| ProcessError::Patch)?;
    noise.geometry = input.geometry.clone();
    let mut count = vec![0u16; size];
    let mut patch = DMatrix::zeros(frames, width.pow(3));
    let mut indices = Vec::with_capacity(patch.ncols());
    let [xs, ys, zs] = [w, h, d].map(|n| starts(n, width));
    for z in zs {
        for &y in &ys {
            for &x in &xs {
                indices.clear();
                for k in z..z + width {
                    for j in y..y + width {
                        let start = x + w * (j + h * k);
                        indices.extend(start..start + width);
                    }
                }
                for (col, &i) in indices.iter().enumerate() {
                    for t in 0..frames {
                        patch[(t, col)] = f64::from(input.voxels()[t * size + i]);
                    }
                }
                let sigma = project(&mut patch)?;
                for (col, &i) in indices.iter().enumerate() {
                    count[i] += 1;
                    let n = f64::from(count[i]);
                    let update = |dest: &mut f32, value: f64| {
                        let prev = f64::from(*dest);
                        *dest = (prev + (value - prev) / n) as f32;
                    };
                    update(&mut noise.voxels_mut()[i], sigma);
                    for t in 0..frames {
                        update(&mut series.voxels_mut()[t * size + i], patch[(t, col)]);
                    }
                }
            }
        }
    }
    if !series
        .voxels()
        .iter()
        .chain(noise.voxels())
        .all(|v| v.is_finite())
    {
        return Err(ProcessError::Decomposition);
    }
    Ok(Denoised { series, noise })
}
