//! Reproducible synthetic MRI phantoms.
use mri_core::{Error, Volume, voxel_count};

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

#[cfg(test)]
mod tests {
    use super::*;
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
