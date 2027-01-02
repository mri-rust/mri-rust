# mri-flair

Simulate fluid-attenuated inversion recovery (FLAIR) in Rust.
The library depends only on `mri-core`. Enable the `flair` wrapper feature
to access it as `mri::flair`.

```rust
use mri_flair::Sequence;

fn main() -> Result<(), mri_flair::Error> {
    let model = Sequence::nulling(9000., 100., 4000.)?;
    let fluid = model.signal(4000., 2000., 1.)?;
    assert!(fluid < 1e-12);
    let early = Sequence::new(9000., 1000., 100.)?;
    assert!(early.signal(4000., 2000., 1.)? > 0.4);
    let held = model.with_inversion_factor(0.8)?;
    assert!(held.signal(4000., 2000., 1.)? > 0.08);
    let tuned = Sequence::nulling_with_factor(9000., 100., 4000., 0.8)?;
    assert!(tuned.signal(4000., 2000., 1.)? < 1e-12);
    let curve = early.with_inversion_factor(0.8)?.sweep(4000., 301, 4000., 2000., 1.)?;
    assert!(curve[0].signed_signal < 0.);
    assert!(curve[300].signed_signal > 0.);
    Ok(())
}
```

`Sequence::new(tr_ms, ti_ms, te_ms)` specifies all three times.
`Sequence::nulling(tr_ms, te_ms, target_t1_ms)` calculates the inversion
time for a specified T1. All times use milliseconds.

The default inversion factor is 1. Use `with_inversion_factor` to keep TI
fixed or `nulling_with_factor` to recalculate TI. The factor is the fraction
of the pre-pulse longitudinal magnetization retained with reversed sign.
`signal` returns the magnitude of `signed_signal`. The `sweep` method
evaluates signed signal from the sequence's TI through the supplied end
time, including both endpoints.

Use `model.synthesize(&t1, &t2, Some(&pd))` with aligned 3D quantitative
maps. Use `None` for unit proton density in tissue. Both relaxation times
zero denote background, where supplied density must also be zero. The
result preserves the input geometry and uses the same scale as density.

## Check predictions against measurements

```rust
use mri_flair::{Measurement, PhantomModel};

fn main() -> Result<(), mri_flair::Error> {
    let data = Measurement::parse_table("500 480\n2000 7\n3500 318")?;
    let model = PhantomModel {
        t1_ms: 4000., t2_ms: 2000., tr_ms: 9000., te_ms: 100., inversion_factor: 0.8,
    };
    let result = model.compare(&data, &[2000.])?;
    assert_eq!(result.calibration.count, 2);
    assert_eq!(result.held_out.count, 1);
    let cv = model.leave_one_ti_out(&data)?;
    assert_eq!(cv.folds.len(), 3);
    assert_eq!(cv.held_out.count, data.len());
    assert_eq!(cv.folds[1].ti_ms, 2000.);
    assert_eq!(cv.folds[1].scale, result.scale);
    Ok(())
}
```

Supply measurements from the same compartment at different inversion
times. The fit estimates one common scale, absorbing gain and density.
The input T1, T2, repetition time, echo time and inversion factor stay
fixed. Each `Prediction` gives the scaled magnitude and residual in the
observed units. For `leave_one_ti_out`, each fold fits the scale without
any repeats of the tested delay. Folds are sorted by TI. Predictions
retain the input order. See [phantom comparisons](https://github.com/mri-rust/mri-rust/blob/main/spec/index.md#phantom-comparisons).

For research simulation only. Ordinary weighted scans do not provide
quantitative relaxation times. See the [model, sources and limits](https://github.com/mri-rust/mri-rust/blob/main/spec/index.md#flair-simulation)
and the [interactive phantom](https://mri-rust.github.io/#flair).
