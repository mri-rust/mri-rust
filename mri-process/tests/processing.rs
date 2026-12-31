use mri_core::Volume;
use mri_process::{
    Fit, Normalization, ProcessError as E, normalize_with, overlap, region_stats, smooth,
};

fn row(data: &[f32]) -> Volume {
    Volume::new([data.len(), 1, 1], data.to_vec()).unwrap()
}

#[test]
fn masked_statistics_and_z_scores_exclude_background() {
    let mut image = row(&[999., 1., 3., 5., 7.]);
    let mask = row(&[0., 1., 1., 1., 1.]);
    let stats = region_stats(&image, Some(&mask)).unwrap();
    assert_eq!(stats.count, 4);
    assert_eq!((stats.min, stats.max, stats.mean), (1., 7., 4.));
    assert_eq!(stats.std_dev, 5f64.sqrt());
    let fit = normalize_with(&mut image, Some(&mask), Normalization::ZScore).unwrap();
    assert_eq!(
        fit,
        Fit::ZScore {
            mean: 4.,
            std_dev: 5f64.sqrt()
        }
    );
    assert_eq!(image.voxels()[0], 0.);
    let scaled = region_stats(&image, Some(&mask)).unwrap();
    assert!(scaled.mean.abs() < 1e-6 && (scaled.std_dev - 1.).abs() < 1e-6);
    assert_eq!(image.geometry, mask.geometry);
}

#[test]
fn interpolated_percentiles_clip_tails_and_preserve_voxel_order() {
    let mut image = row(&[4., 0., 2., 1000., -80.]);
    let mask = row(&[1., 1., 1., 1., 0.]);
    let fit = normalize_with(
        &mut image,
        Some(&mask),
        Normalization::Percentiles {
            low: 25.,
            high: 75.,
        },
    )
    .unwrap();
    assert_eq!(
        fit,
        Fit::Range {
            low: 1.5,
            high: 253.
        }
    );
    assert_eq!(image.voxels(), &[2.5 / 251.5, 0., 0.5 / 251.5, 1., 0.]);
    let mut extreme = row(&[f32::MIN, 0., f32::MAX]);
    normalize_with(
        &mut extreme,
        None,
        Normalization::Percentiles {
            low: 0.,
            high: 100.,
        },
    )
    .unwrap();
    assert_eq!(extreme.voxels(), &[0., 0.5, 1.]);
}

#[test]
fn failing_fit_never_mutates_input() {
    let mut image = row(&[4., 4., 4., 7.]);
    let original = image.clone();
    let empty = row(&[0.; 4]);
    let mask = row(&[1., 1., 1., 0.]);
    for (region, method, error) in [
        (&empty, Normalization::MinMax, E::EmptyRegion),
        (&mask, Normalization::ZScore, E::ZeroVariance),
        (
            &mask,
            Normalization::Percentiles { low: 2., high: 98. },
            E::CollapsedRange,
        ),
        (
            &mask,
            Normalization::Percentiles { low: 5., high: 5. },
            E::Percentiles,
        ),
        (
            &mask,
            Normalization::Percentiles {
                low: f64::NAN,
                high: 5.,
            },
            E::Percentiles,
        ),
        (
            &mask,
            Normalization::Percentiles {
                low: 1.,
                high: 101.,
            },
            E::Percentiles,
        ),
    ] {
        assert_eq!(normalize_with(&mut image, Some(region), method), Err(error));
        assert!(image == original);
    }
    normalize_with(&mut image, Some(&mask), Normalization::MinMax).unwrap();
    assert_eq!(image.voxels(), &[0.; 4]);
    image.voxels_mut()[3] = f32::NAN;
    assert_eq!(region_stats(&image, Some(&mask)), Err(E::NonFinite));
}

#[test]
fn mask_quality_and_alignment() {
    let a = row(&[1., 1., 0., 0.]);
    let b = row(&[1., 0., 1., 0.]);
    let result = overlap(&a, &b).unwrap();
    assert_eq!(
        (
            result.first,
            result.second,
            result.intersection,
            result.union
        ),
        (2, 2, 1, 3)
    );
    assert_eq!((result.dice, result.jaccard), (0.5, 1. / 3.));
    assert_eq!(overlap(&a, &a).unwrap().dice, 1.);
    assert_eq!(overlap(&a, &row(&[0., 0., 1., 1.])).unwrap().dice, 0.);
    let empty = row(&[0.; 4]);
    assert_eq!(overlap(&empty, &empty), Err(E::EmptyRegion));
    assert_eq!(overlap(&empty, &a).unwrap().jaccard, 0.);
    let mut shifted = b.clone();
    shifted.geometry.affine[0][3] = 1.;
    assert_eq!(overlap(&a, &shifted), Err(E::GridMismatch));
    assert_eq!(region_stats(&a, Some(&shifted)), Err(E::GridMismatch));
    assert_eq!(overlap(&a, &row(&[0.])), Err(E::GridMismatch));
    for bad in [0.5, 2., f32::INFINITY, f32::NAN] {
        let invalid = row(&[bad; 4]);
        assert_eq!(overlap(&invalid, &a), Err(E::InvalidMask));
        assert_eq!(region_stats(&a, Some(&invalid)), Err(E::InvalidMask));
    }
}

#[test]
fn gaussian_uses_physical_axis_lengths_and_preserves_geometry() {
    let mut image = Volume::new([9, 9, 9], vec![0.; 729]).unwrap();
    image.voxels_mut()[364] = 1.;
    image.geometry.affine = [[0., -2., 0., 10.], [1., 0., 0., 4.], [0., 0., 3., -12.]];
    image.geometry.spacing = [1., 2., 3.];
    let original = image.clone();
    smooth(&mut image, 2.).unwrap();
    let center = image.get([4, 4, 4]).unwrap();
    assert!((image.get([5, 4, 4]).unwrap() / center - 0.5).abs() < 1e-6);
    assert!((image.get([4, 5, 4]).unwrap() / center - 0.0625).abs() < 1e-6);
    assert!((image.voxels().iter().sum::<f32>() - 1.).abs() < 1e-5);
    assert_eq!(image.geometry, original.geometry);
    let mut microns = original;
    microns.geometry.sform_code = 0;
    microns.geometry.units = 3;
    microns.geometry.spacing = [1000., 2000., 3000.];
    smooth(&mut microns, 2.).unwrap();
    assert_eq!(image.voxels(), microns.voxels());
}

#[test]
fn reflected_edges_and_extreme_parameters() {
    let mut constant = row(&[7., 7.]);
    smooth(&mut constant, 12.).unwrap();
    assert_eq!(constant.voxels(), &[7., 7.]);
    let mut image = row(&[1., 0.]);
    for bad in [0., -1., f64::INFINITY, f64::NAN] {
        assert_eq!(smooth(&mut image, bad), Err(E::Width));
    }
    assert_eq!(smooth(&mut image, 1e20), Err(E::KernelSize));
    image.geometry.units = 0;
    assert_eq!(smooth(&mut image, 2.), Err(E::Units));
    image.geometry.units = 2;
    image.geometry.affine[0][1] = 0.3;
    assert_eq!(smooth(&mut image, 2.), Err(E::Shear));
    image.geometry.sform_code = 0;
    image.geometry.spacing[0] = 0.;
    assert_eq!(smooth(&mut image, 2.), Err(E::Spacing));
    assert_eq!(image.voxels(), &[1., 0.]);
}
