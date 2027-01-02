//! Matched idealized tissue maps and a corresponding noiseless FLAIR image.
use mri_core::{Error, Volume, voxel_count};
use mri_flair::Sequence;

/// Synthetic fluid compartment as [T1 in ms, T2 in ms, relative density].
pub const PHANTOM_FLUID: [f32; 3] = [4000., 2000., 1.];

/// Select the quantity stored in a geometric relaxation phantom.
#[derive(Clone, Copy, Debug)]
pub enum Contrast {
    T1,
    T2,
    ProtonDensity,
    Flair(Sequence),
}

/// T1 and T2 maps use milliseconds. Density is relative to fluid.
/// The four compartments use illustrative constants, not measurements.
/// No random noise is added, so direct and map-based simulations agree.
pub fn relaxation_phantom(shape: [usize; 3], contrast: Contrast) -> Result<Volume, Error> {
    let mut values = Vec::with_capacity(voxel_count(shape)?);
    // Precompute signals once per compartment, using the same precision as the maps.
    let [fluid, inner, outer, focus] = [
        PHANTOM_FLUID,
        [900., 75., 0.75],
        [1400., 100., 0.85],
        [1700., 220., 0.95],
    ]
    .map(|[t1, t2, pd]| match contrast {
        Contrast::T1 => t1,
        Contrast::T2 => t2,
        Contrast::ProtonDensity => pd,
        Contrast::Flair(sequence) => sequence
            .signal(t1.into(), t2.into(), pd.into())
            .expect("fixed phantom tissue parameters are positive and finite")
            as f32,
    });
    let [w, h, d] = shape;
    let coordinate = |i: usize, n: usize| (2. * i as f32 + 1.) / n as f32 - 1.;
    for k in 0..d {
        let z = coordinate(k, d);
        for j in 0..h {
            let y = coordinate(j, h);
            for i in 0..w {
                let x = coordinate(i, w);
                let radius = (x / 0.8).powi(2) + (y / 0.94).powi(2) + (z / 0.9).powi(2);
                let cavity =
                    ((x.abs() - 0.15) / 0.09).powi(2) + (y / 0.28).powi(2) + (z / 0.36).powi(2);
                let spot =
                    ((x - 0.4) / 0.09).powi(2) + ((y - 0.1) / 0.12).powi(2) + (z / 0.15).powi(2);
                values.push(if radius >= 1. {
                    0.
                } else if cavity < 1. || radius >= 0.9 {
                    fluid
                } else if spot < 1. {
                    focus
                } else if radius < 0.55 {
                    inner
                } else {
                    outer
                });
            }
        }
    }
    Volume::new(shape, values)
}
