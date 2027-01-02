# mri-flair

Simulate ideal fluid-attenuated inversion recovery (FLAIR) magnitude in Rust.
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
    Ok(())
}
```

`Sequence::new(tr_ms, ti_ms, te_ms)` specifies all three times.
`Sequence::nulling(tr_ms, te_ms, target_t1_ms)` calculates the inversion
time for a specified T1. All times use milliseconds.

Use `model.synthesize(&t1, &t2, Some(&pd))` with aligned 3D quantitative
maps. Use `None` for unit proton density in tissue. Both relaxation times
zero denote background, where supplied density must also be zero. The
result preserves the input geometry and uses the same scale as density.

For research simulation only. Ordinary weighted scans do not provide
quantitative relaxation times. See the [model, sources and limits](https://github.com/mri-rust/mri-rust/blob/main/spec/index.md#flair-simulation)
and the [interactive phantom](https://mri-rust.github.io/#flair).
