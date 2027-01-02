//! Reproducible synthetic MRI phantoms.
mod relaxation;
use mri_core::{Error, Volume, voxel_count};
pub use relaxation::{Contrast, PHANTOM_FLUID, relaxation_phantom};

/// Generate nested ellipsoids, two dark cavities and seeded background noise.
/// The pattern is geometric, with no patient images or identifying metadata.
///
/// ```
/// let image = mri_fake::phantom([64, 64, 32], 42)?;
/// assert_eq!(image.voxels().len(), 131072);
/// # Ok::<(), mri_core::Error>(())
/// ```
pub fn phantom(shape: [usize; 3], seed: u64) -> Result<Volume, Error> {
    let mut values = Vec::with_capacity(voxel_count(shape)?);
    let [width, height, depth] = shape;
    let coordinate = |i: usize, n: usize| (2. * i as f32 + 1.) / n as f32 - 1.;
    let mut state = seed;
    for k in 0..depth {
        let z = coordinate(k, depth);
        for j in 0..height {
            let y = coordinate(j, height);
            for i in 0..width {
                let x = coordinate(i, width);
                let radius = (x / 0.8).powi(2) + (y / 0.94).powi(2) + (z / 0.9).powi(2);
                let cavity =
                    ((x.abs() - 0.15) / 0.09).powi(2) + (y / 0.28).powi(2) + (z / 0.36).powi(2);
                let base = if cavity < 1. {
                    22.
                } else if radius < 0.55 {
                    96.
                } else if radius < 0.79 {
                    64.
                } else if radius < 0.9 {
                    12.
                } else if radius < 1. {
                    80.
                } else {
                    0.
                };
                // A fixed LCG makes the test pattern independent of RNG crate versions.
                state = state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                let noise = (state >> 48) as f32 / 16384.;
                values.push(base + noise);
            }
        }
    }
    Volume::new(shape, values)
}

/// An asymmetric test image with one intensity-200 landmark at `[w/2,h/4,d/2]`.
/// Increasing voxel indices point anterior, left and superior. The reference
/// voxel `[w/2,h/2,d/2]` is at the world origin. Use h >= 2 for a lateral marker.
pub fn landmark_phantom(shape: [usize; 3], seed: u64) -> Result<Volume, Error> {
    let mut v = phantom(shape, seed)?;
    let [w, h, _] = shape;
    let [i, j, k] = shape.map(|n| n / 2);
    v.voxels_mut()[i + w * (h / 4 + h * k)] = 200.;
    v.geometry.spacing = [1.5, 2., 3.];
    v.geometry.affine = [
        [0., -2., 0., 2. * j as f32],
        [1.5, 0., 0., -1.5 * i as f32],
        [0., 0., 3., -3. * k as f32],
    ];
    Ok(v)
}

/// A uniform ellipsoid of intensity 100 with a known multiplicative gain.
/// Background is zero. The second returned volume is the exact gain field.
pub fn biased_phantom(shape: [usize; 3]) -> Result<(Volume, Volume), Error> {
    let count = voxel_count(shape)?;
    let mut values = Vec::with_capacity(count);
    let mut gain = Vec::with_capacity(count);
    let [w, h, d] = shape;
    let coordinate = |i: usize, n: usize| (2. * i as f32 + 1.) / n as f32 - 1.;
    for k in 0..d {
        let z = coordinate(k, d);
        for j in 0..h {
            let y = coordinate(j, h);
            for i in 0..w {
                let x = coordinate(i, w);
                let g = (0.35 * x - 0.15 * y + 0.1 * z * z).exp();
                gain.push(g);
                values.push(if x * x + y * y + z * z <= 0.8 {
                    100. * g
                } else {
                    0.
                });
            }
        }
    }
    Ok((Volume::new(shape, values)?, Volume::new(shape, gain)?))
}

/// Repeat the geometric phantom with independently seeded background noise.
/// Frame zero is identical to `phantom(shape, seed)`.
pub fn repeated(shape: [usize; 3], frames: usize, seed: u64) -> Result<mri_core::Series, Error> {
    let [x, y, z] = shape;
    let dimensions = [x, y, z, frames];
    let mut data = Vec::with_capacity(mri_core::series_count(dimensions)?);
    for i in 0..frames {
        let volume = phantom(shape, seed.wrapping_add(i as u64))?;
        data.extend_from_slice(volume.voxels());
    }
    mri_core::Series::new(dimensions, data)
}

/// A stationary seeded phantom with a bright sphere travelling along the x axis.
/// Frame zero starts at x = width / 4. The marker moves to its reflection and
/// back once per loop. Each frame lasts 250 milliseconds.
pub fn moving(shape: [usize; 3], frames: usize, seed: u64) -> Result<mri_core::Series, Error> {
    let [w, h, d] = shape;
    let dimensions = [w, h, d, frames];
    let count = mri_core::series_count(dimensions)?;
    let base = phantom(shape, seed)?;
    let mut values = Vec::with_capacity(count);
    let left = w / 4;
    let travel = w - 1 - 2 * left;
    let radius = w.min(h).min(d) / 10;
    for frame in 0..frames {
        let start = values.len();
        values.extend_from_slice(base.voxels());
        let phase = frame.min(frames - frame);
        let x = left + (phase * travel + frames / 4) / (frames / 2).max(1);
        let [y, z] = [h / 2, d / 2];
        for k in z - radius..=z + radius {
            for j in y - radius..=y + radius {
                for i in x - radius..=x + radius {
                    if i.abs_diff(x).pow(2) + j.abs_diff(y).pow(2) + k.abs_diff(z).pow(2)
                        <= radius.pow(2)
                    {
                        values[start + i + w * (j + h * k)] = 200.;
                    }
                }
            }
        }
    }
    let mut series = mri_core::Series::new(dimensions, values)?;
    series.timing = mri_core::Timing {
        step: 250.,
        offset: 0.,
        units: 16,
    };
    Ok(series)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn moving_marker_loops_over_a_fixed_background() {
        let data = moving([16, 12, 10], 8, 42).unwrap();
        assert_eq!(data.timing.interval_seconds(), Some(0.25));
        let left = data.signal([4, 6, 5]).unwrap();
        assert_eq!(left[0], 200.);
        assert!(left[4] < 100.);
        assert_eq!(data.signal([11, 6, 5]).unwrap()[4], 200.);
        assert_eq!(data.frame(1), data.frame(7));
        assert!(moving([16, 12, 10], 0, 42).is_err());
    }
    #[test]
    fn reproducible_and_spatial() {
        let a = phantom([9; 3], 0).unwrap();
        assert!(a == phantom([9; 3], 0).unwrap());
        assert!(a != phantom([9; 3], 1).unwrap());
        assert!(a.get([4; 3]).unwrap() > 90.);
        assert!(a.get([0; 3]).unwrap() < 4.);
        assert!(phantom([usize::MAX; 3], 0).is_err());
    }
}
