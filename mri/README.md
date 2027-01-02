# mri

MRI volume tools with optional NIfTI, processing, rendering, synthetic data and CLI features.

The default build includes `nifti`, `process`, `render`, `fake`, `flair`, and `cli`. Disable
defaults for the core volume type alone. Enable individual features for
library use. Both `render` and `cli` include the PNG encoder. The renderer
uses the processing crate for geometry, mask checks and intensity limits.
Use `mri::flair::Sequence` to simulate ideal or partial inversion recovery
from quantitative T1 and T2 maps and optional proton density.
Use `mri::flair::PhantomModel::compare` to check predicted magnitudes
against measurements at inversion times excluded from the scale fit.
Use `PhantomModel::leave_one_ti_out` to test each distinct time in turn.

```rust
fn main() -> mri::nifti::Result<()> {
    let mut v = mri::fake::phantom([64, 64, 32], 42)?;
    mri::process::normalize(&mut v)?;
    mri::nifti::write("scaled.nii.gz", &v)
}
```

See the [documentation](https://mri-rust.github.io/) for CLI examples.
