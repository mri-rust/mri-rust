# MRI Rust

Read, write, and process 3D magnetic resonance images in Rust. Start with a
synthetic phantom and inspect the result in the [interactive documentation](https://mri-rust.github.io/).

```sh
cargo install mri
mri fake --help
mri fake --seed 42 --shape 128,128,41 -o scan.nii.gz
mri info scan.nii.gz
mri convert scan.nii.gz scan.nii
mri normalize scan.nii scaled.nii
mri threshold scaled.nii mask.nii.gz --cutoff 0.5
```

Install [mri from crates.io](https://crates.io/crates/mri) with Rust 1.99 or later. Use fresh filenames.
See [INSTALL.md](INSTALL.md) for Cargo, Homebrew, Chocolatey, Scoop, and APT.

## Processing on the development branch

The following commands are new since crates.io 0.1.0. Build from this
checkout with `cargo build --release --locked -p mri`. In a new working
directory, run that binary or install the [GitHub build](INSTALL.md#directly-from-github).
The example compares two thresholds on the same synthetic image.

```sh
mri fake --seed 42 --shape 64,64,32 -o sample.nii.gz
mri threshold sample.nii.gz region.nii --cutoff 40
mri stats sample.nii.gz --mask region.nii
mri normalize sample.nii.gz robust.nii --mask region.nii --percentiles 2 98 --report
mri normalize sample.nii.gz z.nii --mask region.nii --zscore --report
mri stats z.nii --mask region.nii
mri threshold sample.nii.gz bright.nii --cutoff 85
mri overlap region.nii bright.nii
mri smooth sample.nii.gz blurred.nii.gz --fwhm-mm 2
```

Use percentile scaling when a few extreme values dominate the range. Use
z-scores when relative intensity within a chosen region matters. Both methods
zero voxels outside an optional binary mask. The mask must match the image's
shape and spatial metadata exactly. Compare overlap only for masks already
on the same grid. Smoothing blurs boundaries, so keep the original intensities
and avoid smoothing masks. See the [processing assessment](tasks.md) and
[precise behavior](spec/index.md).

## Libraries

| Crate | Wrapper feature | Purpose |
| --- | --- | --- |
| [mri](mri/) | defaults | Library entry point and the installable `mri` command |
| [mri-core](mri-core/) | always available | Volume, geometry and checked indexing |
| [mri-nifti](mri-nifti/) | `nifti` | Read and write .nii and .nii.gz |
| [mri-process](mri-process/) | `process` | Region statistics, normalization, mask overlap and Gaussian smoothing |
| [mri-fake](mri-fake/) | `fake` | Geometric phantom with seeded noise |
| [mri-cli](mri-cli/) | `cli` | Argument parsing and command implementations |

The wrapper enables all four features by default for `cargo install mri`.
Library users can disable defaults and enable only the features they need.

```toml
[dependencies]
mri = { version = "0.1", default-features = false, features = ["fake", "nifti", "process"] }
```

```rust
fn main() -> mri::nifti::Result<()> {
    let mut image = mri::fake::phantom([128, 128, 41], 42)?;
    mri::process::normalize(&mut image)?;
    mri::process::threshold(&mut image, 0.5)?;
    mri::nifti::write("mask.nii.gz", &image)
}
```

## Scope and data handling

This release supports single-file scalar NIfTI-1 volumes. Output is float32
with spatial calibration preserved. Other metadata, including free text and
extensions, is discarded. DICOM, 4D series, and raw scanner data are outside
the current scope. See the [format and processing specification](spec/index.md).

The CLI runs locally. Images, filenames, and metadata may identify individuals.
Use synthetic data in examples, tests, bug reports, and screenshots. These
tools do not anonymize images and have no clinical validation.

## Development

- `bin/ci` runs formatting, Clippy, unit, integration, and documentation tests and checks each feature separately.
- `uv run --with nibabel python bin/test-nibabel` checks scaling and orientation with an independent reader.
- `uv run --with nibabel --with scipy python bin/test-processing` checks processing on synthetic images.
- `cargo doc --workspace --no-deps` builds the API reference.
- `make site` checks and builds the [SvelteKit and Lily documentation](mri-rust.github.io/).
- [Packaging](packaging/README.md) describes builds, release artifacts and signing.

Licensed under the [MIT License](LICENSE.md).
