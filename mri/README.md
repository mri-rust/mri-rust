# mri

MRI volume tools with optional NIfTI, processing, rendering, synthetic data and CLI features.

The default build includes `nifti`, `process`, `render`, `fake`, and `cli`. Disable
defaults for the core volume type alone. Enable individual features for
library use. Both `render` and `cli` include the PNG encoder. The renderer
uses the processing crate for geometry, mask checks and intensity limits.

```rust
fn main() -> mri::nifti::Result<()> {
    let mut v = mri::fake::phantom([64, 64, 32], 42)?;
    mri::process::normalize(&mut v)?;
    mri::nifti::write("scaled.nii.gz", &v)
}
```

See the [documentation](https://mri-rust.github.io/) for CLI examples.
