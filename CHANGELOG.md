# MRI Rust releases

## 0.3.0

- Stream large 4D NIfTI series through `series-info`, `roi` and the
  new `temporal` command. Create 3D maps of mean, population standard
  deviation, minimum or maximum. Stream up to 2,147,483,648 samples
  across frames. The per-frame and whole-buffer limit stays at 134,217,728.
- Inspect headers, voxel coordinates and batches. Export PNG montages
  and contact sheets or use `mri preview` in a terminal.
- Simulate FLAIR from quantitative maps, explore partial inversion and
  test phantom predictions at held-out inversion times with `mri-flair`.
  The bundled readings are synthetic. Physical validation remains open.
- Play local 4D series in the [viewer](https://mri-rust.github.io/),
  measure a box region and compare the signal with the CLI. Browser
  processing stays on the device and uses smaller sample limits.
- Install the wrapper and CLI with `cargo install mri --locked`. This
  release uses the registry version of the Rust `itk` crate for N4 geometry.

Use Rust 1.99 or later. See the [installation guide](https://github.com/mri-rust/mri-rust/blob/mri-v0.3.0/INSTALL.md)
for binary packages. These research tools have no clinical validation.
