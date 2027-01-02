use mri_core::Volume;
use mri_flair::{Error, Sequence};

#[test]
fn finite_tr_null_and_long_tr_limit() {
    let seq = Sequence::nulling(9000., 100., 4000.).unwrap();
    assert!((seq.ti_ms() - 2371.762486572792).abs() < 1e-9);
    assert!(seq.signal(4000., 2000., 1.).unwrap() < 1e-12);
    assert!(seq.signal(900., 75., 0.75).unwrap() > 0.16);
    let long = Sequence::nulling(100_000., 50., 1000.).unwrap();
    assert!((long.ti_ms() - 1000. * std::f64::consts::LN_2).abs() < 1e-10);
    // When T1 dwarfs TR, cancellation in the naive logarithm would give zero.
    assert!((Sequence::nulling(9000., 100., 1e25).unwrap().ti_ms() - 4500.).abs() < 1e-9);
}

#[test]
fn exact_powers_of_two_check_magnitude_on_both_sides_of_the_null() {
    let log = std::f64::consts::LN_2;
    // T1=1000, TR=4*T1*ln(2), T2=100, TE=T2*ln(2), density=0.8.
    let at = |n| {
        Sequence::new(4000. * log, n * 1000. * log, 100. * log)
            .unwrap()
            .signal(1000., 100., 0.8)
            .unwrap()
    };
    assert!((at(1.) - 0.025).abs() < 1e-14);
    assert!((at(2.) - 0.225).abs() < 1e-14);
    // With TR = T1 ln(4), TI = T1 ln(8/7), recovery = -1/2.
    let negative = Sequence::new(2000. * log, 1000. * (8_f64 / 7.).ln(), 100. * log).unwrap();
    assert!((negative.signal(1000., 100., 0.8).unwrap() - 0.2).abs() < 1e-14);
}

#[test]
fn invalid_parameters_are_rejected() {
    for x in [0., -1., f64::NAN, f64::INFINITY] {
        assert_eq!(Sequence::new(x, 40., 5.), Err(Error::Timing));
        assert_eq!(Sequence::new(100., x, 5.), Err(Error::Timing));
        assert_eq!(Sequence::new(100., 40., x), Err(Error::Timing));
        assert_eq!(Sequence::nulling(100., 5., x), Err(Error::Relaxation));
        let seq = Sequence::new(100., 40., 5.).unwrap();
        assert_eq!(seq.signal(x, 1., 1.), Err(Error::Relaxation));
        assert_eq!(seq.signal(1., x, 0.), Err(Error::Relaxation));
        if x != 0. {
            assert_eq!(seq.signal(1., 1., x), Err(Error::Density));
        }
    }
    assert_eq!(Sequence::new(100., 90., 10.), Err(Error::Timing));
    assert!(Sequence::nulling(100., 95., 1000.).is_err());
}

#[test]
fn paired_maps_preserve_geometry_and_validate_background_and_grids() {
    let seq = Sequence::new(9000., 1000., 100.).unwrap();
    let map = |values: [f32; 2]| {
        let mut v = Volume::new([1, 2, 1], values.to_vec()).unwrap();
        v.geometry.affine[1][3] = 19.;
        v
    };
    let t1 = map([0., 4000.]);
    let t2 = map([0., 2000.]);
    let pd = map([0., 0.5]);
    let unit = seq.synthesize(&t1, &t2, None).unwrap();
    assert_eq!(unit.geometry, t1.geometry);
    assert_eq!(unit.shape(), t1.shape());
    assert_eq!(unit.voxels()[0], 0.);
    assert!((unit.voxels()[1] - 0.43014818).abs() < 1e-7);
    assert_eq!(
        seq.synthesize(&t1, &t2, Some(&pd)).unwrap().voxels()[1],
        unit.voxels()[1] / 2.
    );
    let mut shifted = t2.clone();
    shifted.geometry.affine[0][3] += 1.;
    assert!(matches!(
        seq.synthesize(&t1, &shifted, None),
        Err(Error::Grid)
    ));
    let other_shape = Volume::new([2, 1, 1], vec![0., 1.]).unwrap();
    assert!(matches!(
        seq.synthesize(&t1, &t2, Some(&other_shape)),
        Err(Error::Grid)
    ));
    assert!(seq.synthesize(&t1, &map([2., 3.]), None).is_err());
    assert!(seq.synthesize(&t1, &t2, Some(&map([1., 1.]))).is_err());
    assert!(seq.synthesize(&t1, &t2, Some(&map([0., -1.]))).is_err());
    assert!(
        seq.synthesize(&t1, &map([0., f32::NAN]), Some(&pd))
            .is_err()
    );
    assert_eq!(t1.voxels(), &[0., 4000.]);
}

#[test]
fn partial_inversion_matches_independent_relaxation_steps() {
    for factor in [1., 0.92, 0.8, 0.4, 0.01] {
        for (t1, t2, pd) in [
            (4000_f64, 2000_f64, 1.),
            (900., 75., 0.75),
            (1700., 220., 0.95),
        ] {
            let null = Sequence::nulling_with_factor(9000., 100., t1, factor).unwrap();
            assert!(null.signal(t1, t2, pd).unwrap() < 1e-14);
            assert_eq!(null.inversion_factor(), factor);
            let start = Sequence::new(9000., 1., 100.)
                .unwrap()
                .with_inversion_factor(factor)
                .unwrap();
            let points = start.sweep(8800., 257, t1, t2, pd).unwrap();
            for point in points {
                // Recover from the previous excitation, invert, recover again, then decay.
                let pre = 1. - (-(9000. - point.ti_ms) / t1).exp();
                let post = -factor * pre;
                let at_excitation = 1. + (post - 1.) * (-point.ti_ms / t1).exp();
                let expected = pd * at_excitation * (-100. / t2).exp();
                assert!((point.signed_signal - expected).abs() < 1e-14);
                assert_eq!(point.signed_signal < 0., point.ti_ms < null.ti_ms());
            }
        }
    }
}

#[test]
fn holding_ti_and_retuning_have_different_fluid_residuals() {
    let ideal = Sequence::nulling(9000., 100., 4000.).unwrap();
    assert_eq!(
        ideal,
        Sequence::nulling_with_factor(9000., 100., 4000., 1.).unwrap()
    );
    let held = ideal.with_inversion_factor(0.8).unwrap();
    assert_eq!(held.ti_ms(), ideal.ti_ms());
    let residual = held.signal(4000., 2000., 1.).unwrap();
    assert!((residual - 0.08509705807779093).abs() < 1e-12);
    let tuned = Sequence::nulling_with_factor(9000., 100., 4000., 0.8).unwrap();
    assert!((tuned.ti_ms() - 2027.336698427181).abs() < 1e-9);
    assert!(tuned.signal(4000., 2000., 1.).unwrap() < 1e-12);
    let long = Sequence::nulling_with_factor(9000., 100., 1e25, 0.8).unwrap();
    assert!((long.ti_ms() - 4000.).abs() < 1e-9);
}

#[test]
fn sweep_includes_endpoints_and_rejects_invalid_inputs() {
    let start = Sequence::new(9000., 500., 100.).unwrap();
    let points = start.sweep(4000., 4096, 4000., 2000., 1.).unwrap();
    assert_eq!(points.len(), 4096);
    assert_eq!(points.first().unwrap().ti_ms, 500.);
    assert_eq!(points.last().unwrap().ti_ms, 4000.);
    assert!(points.windows(2).all(|w| w[0].ti_ms < w[1].ti_ms));
    for factor in [-0.01, 0., 1.01, f64::INFINITY, f64::NAN] {
        assert_eq!(
            start.with_inversion_factor(factor),
            Err(Error::InversionFactor)
        );
        assert_eq!(
            Sequence::nulling_with_factor(9000., 100., 4000., factor),
            Err(Error::InversionFactor)
        );
    }
    for samples in [0, 1, 4097, usize::MAX] {
        assert_eq!(
            start.sweep(4000., samples, 4000., 2000., 1.),
            Err(Error::Sweep)
        );
    }
    for end in [400., 500., 500_f64.next_up(), 8900., f64::NAN] {
        assert!(start.sweep(end, 3, 4000., 2000., 1.).is_err());
    }
}
