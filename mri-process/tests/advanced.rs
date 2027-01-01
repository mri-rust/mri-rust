use mri_core::{Geometry, Series, Volume};
use mri_process::{self as p, Interpolation::*, ProcessError as E};

fn image(shape: [usize; 3], v: f32) -> Volume {
    Volume::new(shape, vec![v; shape.iter().product()]).unwrap()
}

#[test]
fn disconnect_diagonals_row_wraps_and_ties() {
    let mut v = Volume::new(
        [4, 3, 1],
        vec![0., 0., 1., 1., 1., 1., 0., 0., 0., 0., 0., 1.],
    )
    .unwrap();
    let mut all = v.clone();
    let info = p::filter_components(&mut all, 2, false).unwrap();
    assert_eq!((info.count, info.largest, info.retained), (3, 2, 2));
    assert_eq!(all.voxels().iter().sum::<f32>(), 4.);
    p::filter_components(&mut v, 1, true).unwrap();
    assert_eq!(&v.voxels()[2..4], &[1., 1.]);
    assert_eq!(v.voxels().iter().sum::<f32>(), 2.);
    assert_eq!(p::filter_components(&mut v, 3, true).unwrap().retained, 0);
    assert_eq!(v.voxels(), &[0.; 12]);
}

#[test]
fn closing_respects_anisotropy_and_field_edges() {
    let mut v = image([3, 3, 3], 1.);
    v.geometry.affine[2][2] = 4.;
    v.voxels_mut()[13] = 0.;
    p::close_mask(&mut v, 1.).unwrap();
    assert_eq!(v.voxels(), &[1.; 27]);
    v.voxels_mut()[9..18].fill(0.);
    let original = v.clone();
    p::close_mask(&mut v, 1.).unwrap();
    assert!(v == original);
    assert_eq!(p::close_mask(&mut v, f64::NAN), Err(E::Cleanup));
    v.voxels_mut()[0] = 0.2;
    assert_eq!(p::filter_components(&mut v, 1, false), Err(E::InvalidMask));
}

#[test]
fn known_gain_and_invalid_n4_inputs() {
    let mut gain = image([2; 3], 2.);
    let mut source = image([2; 3], 20.);
    assert_eq!(p::correct_bias(&source, &gain).unwrap().voxels(), &[10.; 8]);
    gain.voxels_mut()[3] = 0.;
    assert!(matches!(
        p::correct_bias(&source, &gain),
        Err(E::NonPositive)
    ));
    source.voxels_mut()[0] = 0.;
    assert!(matches!(
        p::n4_field(&source, Some(&image([2; 3], 1.))),
        Err(E::NonPositive)
    ));
    assert!(matches!(
        p::n4_field(&source, Some(&image([2; 3], 0.))),
        Err(E::EmptyRegion)
    ));
}

#[test]
fn prefer_sform_fallback_to_left_handed_rotated_quaternion() {
    let mut g = Geometry {
        spacing: [1., 2., 3.],
        qform_code: 1,
        qfac: -1.,
        quaternion: [0., 0., std::f32::consts::FRAC_1_SQRT_2],
        offset: [5., 6., 7.],
        ..Default::default()
    };
    assert_eq!(p::voxel_to_world(&g, [1., 2., 3.]).unwrap(), [1., 2., 3.]);
    g.sform_code = 0;
    for (actual, expected) in p::voxel_to_world(&g, [1., 2., 3.])
        .unwrap()
        .into_iter()
        .zip([1., 7., -2.])
    {
        assert!((actual - expected).abs() < 1e-5);
    }
    for (actual, expected) in p::world_to_voxel(&g, [1., 7., -2.])
        .unwrap()
        .into_iter()
        .zip([1., 2., 3.])
    {
        assert!((actual - expected).abs() < 1e-5);
    }
    g.qform_code = 0;
    assert_eq!(p::world_to_voxel(&g, [0.; 3]), Err(E::Transform));
    g.sform_code = 1;
    g.affine[2] = g.affine[0];
    assert_eq!(p::world_to_voxel(&g, [0.; 3]), Err(E::Transform));
}

#[test]
fn interpolation_translation_units_and_padding() {
    let source = Volume::new([2, 2, 2], vec![0., 1., 2., 3., 4., 5., 6., 7.]).unwrap();
    let mut target = image([2, 1, 1], 9.);
    target.geometry.units = 3;
    for (i, row) in target.geometry.affine.iter_mut().enumerate() {
        row[3] = 500.;
        row[i] = 1000.;
    }
    let out = p::resample(&source, &target, Linear).unwrap();
    assert_eq!(out.voxels(), &[3.5, 0.]);
    assert_eq!(out.geometry, target.geometry);
    assert_eq!(
        p::resample(&source, &target, Nearest).unwrap().voxels(),
        &[7., 0.]
    );
    assert!(p::resample(&source, &source, Linear).unwrap() == source);
}

#[test]
fn gradients_must_match_the_frame_order() {
    let table = p::gradients("0 1000", "0 1\n0 0\n0 0", 2).unwrap();
    assert_eq!(table[1].direction, [1., 0., 0.]);
    for values in ["0", "0 1000 1000", "-10 1000", "NaN 1000", "500 1000"] {
        assert_eq!(p::gradients(values, "0 1\n0 0\n0 0", 2), Err(E::Gradients));
    }
    assert_eq!(p::gradients("1000", "2\n0\n0", 1), Err(E::Gradients));
}

#[test]
fn denoise_keeps_constant_frames_and_covers_uneven_edges() {
    let mut s = Series::new(
        [6, 7, 8, 5],
        (1..=5)
            .flat_map(|t| std::iter::repeat_n(t as f32, 336))
            .collect(),
    )
    .unwrap();
    s.timing.step = 0.5;
    for width in [3, 5] {
        let result = p::denoise(&s, width).unwrap();
        assert!(result.series == s);
        assert!(result.noise.voxels().iter().all(|v| v.abs() < 1e-6));
    }
    for invalid in [0, 2, 4, 7, usize::MAX] {
        assert!(matches!(p::denoise(&s, invalid), Err(E::Patch)));
    }
    s.voxels_mut()[1] = f32::INFINITY;
    assert!(matches!(p::denoise(&s, 3), Err(E::NonFinite)));
}

#[test]
fn n4_constant_and_invalid_regions() {
    let mut input = image([4, 5, 6], 0.05);
    let mut mask = image(input.shape(), 1.);
    mask.voxels_mut()[0] = 0.;
    input.voxels_mut()[0] = 1000.;
    let field = p::n4_field(&input, Some(&mask)).unwrap();
    assert_eq!(field.voxels(), &[1.; 120]);
    input.voxels_mut()[0] = f32::NAN;
    assert!(matches!(
        p::n4_field(&input, Some(&mask)),
        Err(E::NonFinite)
    ));
    assert!(matches!(
        p::n4_field(&image([2, 1, 3], 1.), None),
        Err(E::N4Shape)
    ));
    mask.geometry.units = 0;
    assert!(matches!(p::n4_field(&mask, None), Err(E::Units)));
}

#[test]
fn trilinear_and_nearest_on_flipped_permuted_grids() {
    use p::Interpolation;
    let mut src = Volume::new(
        [6, 7, 8],
        (0..336)
            .map(|i| ((i % 6) * 56 + (i / 6 % 7) * 8 + i / 42) as f32)
            .collect(),
    )
    .unwrap();
    src.geometry.affine = [[1.5, 0., 0., 12.], [0., 2., 0., 7.], [0., 0., -2.5, 1.]];
    src.geometry.spacing = [1.5, 2., 2.5];
    src.geometry.qform_code = 1;
    src.geometry.qfac = -1.;
    src.geometry.offset = [12., 7., 1.];
    let mut dest = image([13, 10, 12], 0.);
    dest.geometry.affine = [
        [0., -1., 0., 18.25],
        [1., 0., 0., 6.125],
        [0., 0., -2., 0.75],
    ];
    // Analytic inverse on a ramp. Linear interpolation reproduces it exactly.
    for code in [0, 1] {
        src.geometry.sform_code = code;
        for method in [Linear, Nearest] {
            let out = p::resample(&src, &dest, method).unwrap();
            assert_eq!(out.geometry, dest.geometry);
            for (i, &v) in out.voxels().iter().enumerate() {
                let (x, y, z) = (
                    (6.25 - (i / 13 % 10) as f64) / 1.5,
                    (i.rem_euclid(13) as f64 - 0.875) / 2.,
                    (0.25 + 2. * (i / 130) as f64) / 2.5,
                );
                let value = if !(0.0..=5.).contains(&x)
                    || !(0.0..=6.).contains(&y)
                    || !(0.0..=7.).contains(&z)
                {
                    0.
                } else if matches!(method, Interpolation::Nearest) {
                    56. * x.round() + 8. * y.round() + z.round()
                } else {
                    56. * x + 8. * y + z
                };
                assert!(
                    (v - value as f32).abs() < 2e-5,
                    "{i} {method:?} {x} {y} {z} {v} != {value}"
                );
            }
        }
    }
}

#[test]
fn rank_one_diffusion_against_direct_svd() {
    use nalgebra::DMatrix;
    let mut state = 9u64;
    let mut noise = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 32) as f64 / 4294967296.
    };
    let clean = DMatrix::from_fn(125, 12, |i, t| {
        (70. + (i % 5) as f64 * 5.) * (1. - t as f64 / 22.)
    });
    let noisy = clean.map(|v| (v + 2. * ((0..12).map(|_| noise()).sum::<f64>() - 6.)) as f32);
    let input = Series::new([5, 5, 5, 12], noisy.as_slice().to_vec()).unwrap();
    let result = p::denoise(&input, 5).unwrap();
    let samples = noisy.map(f64::from);
    let means = samples.row_mean();
    let centered = DMatrix::from_fn(125, 12, |i, t| samples[(i, t)] - means[t]);
    let svd = centered.svd(true, true);
    let signal = svd.u.unwrap().column(0) * svd.singular_values[0] * svd.v_t.unwrap().row(0);
    let sigma = (svd
        .singular_values
        .iter()
        .skip(1)
        .map(|s| s * s)
        .sum::<f64>()
        / (11. * 124.))
        .sqrt();
    assert!(
        result
            .noise
            .voxels()
            .iter()
            .all(|&v| (f64::from(v) - sigma).abs() < 1e-5)
    );
    let output = DMatrix::from_column_slice(125, 12, result.series.voxels()).map(f64::from);
    for (i, v) in output.iter().enumerate() {
        assert!((v - means[i / 125] - signal[i]).abs() < 1e-5);
    }
    assert!((&output - &clean).norm() < (&samples - &clean).norm() / 2.);
}
