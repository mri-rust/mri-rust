use mri_flair::{Error, MAX_MEASUREMENTS, MAX_TABLE_BYTES, Measurement, PhantomModel};

fn model() -> PhantomModel {
    let log = std::f64::consts::LN_2;
    PhantomModel {
        t1_ms: 1000.,
        t2_ms: 100.,
        tr_ms: 4000. * log,
        te_ms: 100. * log,
        inversion_factor: 1.,
    }
}

fn row(step: f64, magnitude: f64) -> Measurement {
    Measurement {
        ti_ms: step * 1000. * std::f64::consts::LN_2,
        magnitude,
    }
}

#[test]
fn independent_powers_of_two_scale_and_held_out_errors() {
    // At TI = k*T1*ln(2) the magnitudes at k=1,2,3 are 1,9,13 divided by 32.
    // Observed calibration values 5 and 17⅔ have errors +3 and -1/3 at scale 64.
    let mut data = [
        row(3., 30.),
        row(1., 5.),
        row(2., 18. - 1. / 3.),
        row(3., 23.),
    ];
    let hold_out = [data[0].ti_ms];
    let report = model().compare(&data, &hold_out).unwrap();
    assert!((report.scale - 64.).abs() < 1e-11);
    assert_eq!(report.calibration.count, 2);
    assert_eq!(report.held_out.count, 2);
    assert!((report.calibration.bias - 4. / 3.).abs() < 1e-12);
    assert!((report.held_out.bias - 0.5).abs() < 1e-12);
    assert!((report.held_out.mae - 3.5).abs() < 1e-12);
    assert!((report.held_out.rmse - 12.5_f64.sqrt()).abs() < 1e-12);
    assert_eq!(
        report
            .samples
            .iter()
            .map(|p| p.held_out)
            .collect::<Vec<_>>(),
        [true, false, false, true]
    );
    assert!((report.samples[0].predicted - 26.).abs() < 1e-12);
    assert_eq!(report.samples[3].observed, data[3]);
    data[0].magnitude = 1e100;
    data[3].magnitude = 0.;
    let changed = model().compare(&data, &hold_out).unwrap();
    assert_eq!(report.scale, changed.scale);
    assert_eq!(report.calibration, changed.calibration);
    assert!(changed.held_out.rmse > 1e99);
    assert_eq!(changed.samples[3].predicted, report.samples[3].predicted);
}

#[test]
fn leave_one_ti_out_keeps_repeats_together_and_pools_by_observation() {
    // Unit signals are 1/32 and 9/32. Omitting k=1 gives scale 64;
    // omitting k=2 gives scale 96 from the average of 2 and 4.
    let mut data = [row(1., 2.), row(2., 18.), row(1., 4.)];
    let cv = model().leave_one_ti_out(&data).unwrap();
    assert_eq!(cv.folds.len(), 2);
    assert!((cv.folds[0].scale - 64.).abs() < 1e-10);
    assert!((cv.folds[1].scale - 96.).abs() < 1e-10);
    assert_eq!(cv.folds[0].held_out.count, 2);
    assert_eq!(cv.folds[1].held_out.count, 1);
    assert_eq!(cv.held_out.count, 3);
    for (i, expected) in [0., -9., 2.].into_iter().enumerate() {
        assert_eq!(cv.samples[i].observed, data[i]);
        assert!(cv.samples[i].held_out);
        assert!((cv.samples[i].residual - expected).abs() < 1e-10);
    }
    assert!((cv.held_out.bias + 7. / 3.).abs() < 1e-10);
    assert!((cv.held_out.mae - 11. / 3.).abs() < 1e-10);
    assert!((cv.held_out.rmse - (85_f64 / 3.).sqrt()).abs() < 1e-10);
    // A global sum minus this group would lose the other group's contribution.
    data[0].magnitude = 1e100;
    let changed = model().leave_one_ti_out(&data).unwrap();
    assert_eq!(changed.folds[0].scale, cv.folds[0].scale);
    assert_eq!(changed.samples[2].predicted, cv.samples[2].predicted);
}

#[test]
fn every_fold_agrees_with_an_explicit_holdout_on_unsorted_observations() {
    let m = PhantomModel {
        inversion_factor: 0.8,
        ..model()
    };
    let rows = [
        row(3., 25.),
        row(1., 7.),
        row(2., 17.),
        row(0.4, 1.),
        row(2., 13.),
    ];
    let cv = m.leave_one_ti_out(&rows).unwrap();
    assert_eq!(cv.folds.len(), 4);
    assert!(
        cv.folds
            .windows(2)
            .all(|pair| pair[0].ti_ms < pair[1].ti_ms)
    );
    for fold in &cv.folds {
        let single = m.compare(&rows, &[fold.ti_ms]).unwrap();
        assert_eq!(cv.null_ti_ms, single.null_ti_ms);
        assert!((fold.scale - single.scale).abs() < 1e-10);
        assert!((fold.held_out.rmse - single.held_out.rmse).abs() < 1e-10);
        for (i, p) in single
            .samples
            .iter()
            .enumerate()
            .filter(|(_, p)| p.held_out)
        {
            assert!((cv.samples[i].predicted - p.predicted).abs() < 1e-10);
        }
    }
}

#[test]
fn leave_one_ti_out_rejects_invalid_folds_and_handles_the_full_table_limit() {
    assert_eq!(
        model().leave_one_ti_out(&[row(1., 1.), row(1., 3.)]),
        Err(Error::DistinctDelays)
    );
    assert_eq!(
        model().leave_one_ti_out(&[row(1., 1.), row(2., 0.)]),
        Err(Error::Scale)
    );
    let rows: Vec<_> = (1..=MAX_MEASUREMENTS)
        .map(|i| row(i as f64 / 2000., 1.))
        .collect();
    let cv = model().leave_one_ti_out(&rows).unwrap();
    assert_eq!(cv.folds.len(), MAX_MEASUREMENTS);
    assert_eq!(cv.held_out.count, MAX_MEASUREMENTS);
}

#[test]
fn partial_inversion_uses_magnitude_and_common_scale() {
    // For factor 1/2, TE/T2 = ln 2 and TR/T1 = ln 16, a unit-density
    // magnitude at k=1 is 9/64, at k=2 is 21/64 and at k=3 is 27/64.
    let m = PhantomModel {
        inversion_factor: 0.5,
        ..model()
    };
    let rows = [row(1., 9.), row(2., 21.), row(3., 27.)];
    let r = m.compare(&rows, &[rows[0].ti_ms, rows[2].ti_ms]).unwrap();
    assert!((r.scale - 64.).abs() < 1e-12);
    assert!(r.null_ti_ms.unwrap() < rows[0].ti_ms);
    assert!(r.held_out.rmse < 1e-12);
    let early = Measurement {
        ti_ms: 1000. * (8_f64 / 7.).ln(),
        magnitude: 9.,
    };
    // Before the null the signed echo is negative. Fit the reconstructed magnitude.
    let rows = [early, row(2., 21.)];
    let r = m.compare(&rows, &[early.ti_ms]).unwrap();
    assert!((r.samples[0].predicted - 9.).abs() < 1e-12);
}

#[test]
fn invalid_splits_and_uninformative_calibration_fail() {
    let data = [row(1., 1.), row(1., 2.), row(2., 3.)];
    let ti = data[0].ti_ms;
    for hold_out in [&[][..], &[ti, ti], &[ti, data[2].ti_ms], &[f64::NAN], &[1.]] {
        assert_eq!(model().compare(&data, hold_out), Err(Error::Split));
    }
    let null = 1000. * (32_f64 / 17.).ln();
    let only_null = [
        Measurement {
            ti_ms: null,
            magnitude: 0.01,
        },
        data[0],
    ];
    assert_eq!(model().compare(&only_null, &[ti]), Err(Error::Scale));
    assert_eq!(
        model().compare(&[row(2., 0.), data[0]], &[ti]),
        Err(Error::Scale)
    );
    for v in [-1., f64::INFINITY, f64::NAN] {
        assert_eq!(
            model().compare(&[row(1., v), data[2]], &[ti]),
            Err(Error::Measurements)
        );
    }
    assert_eq!(
        model().compare(&[row(4., 1.), data[0]], &[ti]),
        Err(Error::Timing)
    );
    assert_eq!(
        model().compare(&vec![data[0]; MAX_MEASUREMENTS + 1], &[ti]),
        Err(Error::Measurements)
    );
}

#[test]
fn table_is_bounded_and_rejects_malformed_rows() {
    let rows = Measurement::parse_table("1000\t3.5\r\n\n 500  2e1\n").unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(
        rows[1],
        Measurement {
            ti_ms: 500.,
            magnitude: 20.
        }
    );
    for bad in [
        "123",
        "123 1 extra",
        "0 2",
        "-1 2",
        "1 -2",
        "inf 0",
        "1 NaN",
        "1,2",
        "private 2",
    ] {
        let input = format!("1 10\n\n{bad}\n2 20");
        assert_eq!(
            Measurement::parse_table(&input),
            Err(Error::MeasurementRow(3))
        );
    }
    assert!(Measurement::parse_table(&" ".repeat(MAX_TABLE_BYTES + 1)).is_err());
    assert!(Measurement::parse_table(&"1 2\n".repeat(MAX_MEASUREMENTS + 1)).is_err());
    assert!(Measurement::parse_table("1 2").is_err());
}
