# MRI Rust

Read, write, and process magnetic resonance images in Rust. Explore the
[synthetic phantom](https://mri-rust.github.io/#viewer) in linked axial,
coronal, and sagittal views. Select a voxel to see its original intensity
and the CLI commands for exporting the same slices.

Choose **Open local file** in the [viewer](https://mri-rust.github.io/#viewer)
to inspect a 3D or 4D NIfTI-1 file on your device. **Try 4D demo** plays
a synthetic series with a moving sphere. Pause or drag the frame slider
to inspect the same voxel over time. Select **Max** or **Min** on the
signal graph to jump to the first frame at that intensity. Tilted scans open in native
I, J and K planes with RAS coordinates in millimetres. Adjust **Black**
and **White** to change contrast across all three views. The Rust
WebAssembly reader accepts `.nii` and `.nii.gz` up to 64 MiB and 8,388,608
samples across all frames with at most 1,024 voxels per spatial axis.
It requires a valid unsheared transform
and known units. [Local preview limits](spec/index.md#local-browser-preview)
are separate from the CLI limits.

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
Homebrew users can run `brew install mri-rust/tap/mri` from the
[public tap](https://github.com/mri-rust/homebrew-tap).
See [INSTALL.md](INSTALL.md) for Cargo, Homebrew, WinGet, Chocolatey, Scoop, and APT.

## Processing on the development branch

### Simulate fluid-attenuated inversion recovery

Try the [interactive FLAIR example](https://mri-rust.github.io/#flair)
or use the [GitHub build](INSTALL.md#directly-from-github) to compare two
inversion times on the same synthetic phantom.

```sh
mri fake --flair --ti-ms 1000 --shape 128,128,41 -o early.nii
mri fake --flair --shape 128,128,41 -o nulled.nii
mri batch early.nii nulled.nii --world-mm 64 64 20 \
  --pixel-mm 0.5 --window 0 0.5 --sheet flair.png
mri flair signal --t1-ms 4000 --t2-ms 2000
```

![Synthetic fluid cavities at 1000 ms on the left and at the model null on the right](spec/flair.png)

At 1,000 ms the fluid cavities are bright. The default model calculates
an inversion time of about 2,372 ms, suppressing the fluid signal.
Use `mri flair synthesize` with aligned quantitative relaxation maps in
milliseconds. Ordinary T1- and T2-weighted images cannot supply these values.
This is a simulation for research. See the [model and limits](spec/index.md#flair-simulation).

### Compare partial inversion at fixed and recalculated delays

In the [FLAIR demo](https://mri-rust.github.io/#flair), set the inversion
factor to 0.80, then select **Null fluid**. These commands reproduce the
comparison and save the signed recovery curve and magnitudes as JSON.

```sh
mri fake --flair --shape 128,128,41 --inversion-factor 0.8 \
  --ti-ms 2371.762486572792 -o held.nii
mri fake --flair --shape 128,128,41 --inversion-factor 0.8 -o tuned.nii
mri batch held.nii tuned.nii --world-mm 64 64 20 \
  --pixel-mm 0.5 --window 0 0.5 --sheet comparison.png
mri flair sweep --t1-ms 4000 --t2-ms 2000 --inversion-factor 0.8 > curve.json
```

![Synthetic fluid signal at the original delay on the left and after recalculating TI on the right](spec/partial-inversion.png)

The original delay leaves a simulated fluid magnitude of 0.0851. At
2,027.34 ms the model predicts a null. The CLI reports this calculated
delay separately because it can fall between sampled points.

### Test predictions on held-out phantom measurements

Use `mri flair compare` to check how well a model predicts magnitudes at
inversion times you leave out of calibration. The [interactive example](https://mri-rust.github.io/#flair)
uses [eight synthetic readings](mri-render/examples/flair.tsv). From the
repository root, run

```sh
mri flair compare --table mri-render/examples/flair.tsv \
  --t1-ms 4000 --t2-ms 2000 --inversion-factor 0.8 \
  --hold-out-ms 1500,2000,3000
```

The command fits one scale on five readings and reports a root mean square
error of 0.29 for the other three. The example uses rounded simulation
values. For measured data, supply a table or a set of 3D or 4D NIfTI
images and a matching binary mask. See [phantom comparisons](spec/index.md#phantom-comparisons).

To test every delay in turn, replace `--hold-out-ms 1500,2000,3000` with
`--leave-one-ti-out`. The model predicts each reading using a scale fitted
to the other seven. The pooled root mean square error on this synthetic
table is 0.23 intensity units. With repeated measurements the fit excludes
every reading at the delay being tested.

### Inspect an image without reading its voxels

The 0.3 development version can inspect a 3D or 4D header and produce a
single JSON object for scripts. Use the [GitHub build](INSTALL.md#directly-from-github).

```sh
mri fake --shape 16,18,20 --frames 6 -o series.nii.gz
mri info series.nii.gz --header-only --json
mri series-info series.nii.gz --voxel 8 9 10 --json
```

Header inspection reads 348 decoded bytes. It skips voxel statistics,
extensions and integrity checks on the remaining data. To check all
samples, run `mri info` on a 3D volume or `mri series-info` on a 4D series.
Use `--json` with `info`, `coords`, `stats`, `overlap` or `series-info`. See the
[report fields](spec/index.md#inspection-and-json-reports).

### Compare images at the same point

Use `mri batch` to compare the quick-start phantom with a smoothed copy.
Each line of the report describes one input, including its voxel indices
and intensity at the selected world point. The axial tiles share a scale
and window. Only compare scans already aligned in a common space.

```sh
mri smooth scan.nii.gz smooth.nii.gz --fwhm-mm 4
mri batch scan.nii.gz smooth.nii.gz --world-mm 64 64 20 \
  --pixel-mm 0.5 --window 0 100 --sheet compare.png > checks.jsonl
```

![Synthetic phantom before and after smoothing](spec/batch.png)

Omit the sheet and point to check complete 3D or 4D files one frame at a
time. Use `--header-only` for a quick inventory. A failed input keeps its
position and the command exits 1 after processing the remaining scans.
See [batch quality checks](spec/index.md#batch-quality-checks).

### Check a landmark in world coordinates

```sh
mri fake --landmark --shape 8,8,6 -o marker.nii.gz
mri coords marker.nii.gz --voxel 4 2 3
mri threshold marker.nii.gz marker-mask.nii --cutoff 200
mri coords marker-mask.nii --world-mm 4 0 0 --json
```

The marker is at voxel `[4, 2, 3]`, four millimetres to the right of the
origin. The threshold leaves exactly that voxel in the mask. Run
`mri coords FILE` without a point to inspect the selected transform,
axis directions, spacing, and tilt using just the 3D or 4D header.

### Preview an image in the terminal

Use the [development build](INSTALL.md#directly-from-github) to inspect
an image over SSH or save a plain-text preview.

```sh
mri fake --flair --shape 64,64,17 --ti-ms 2000 -o flair.nii.gz
mri preview flair.nii.gz
mri preview flair.nii.gz --grid 2 2 --width 64 --height 32 > slices.txt
```

Denser characters represent brighter pixels. Add `--mask mask.nii` to
mark coverage with `X`. The preview uses the same orientation and intensity
window as a PNG. Small features can disappear at terminal resolution.

### Export a slice or montage

The [development build](INSTALL.md#directly-from-github) can write a PNG
from a 3D image or a selected 4D frame. This example highlights the
synthetic voxels with intensity 92 or greater.

```sh
mri fake --seed 42 -o phantom.nii.gz
mri threshold phantom.nii.gz bright-mask.nii --cutoff 92
mri snapshot phantom.nii.gz coronal.png --plane coronal --slice 64
mri snapshot phantom.nii.gz montage.png --grid 4 2 --window 0 100 --mask bright-mask.nii
```

![Eight axial slices of a synthetic phantom with an orange mask](spec/snapshot.png)

The default view is axial with right on screen right. For oblique images,
use a native plane such as `--plane k`. For a series, add `--frame 0` to
select the first frame. See the [display conventions](spec/index.md#png-snapshots).

### Compare regions

The following commands are new since crates.io 0.1.0. Cargo fetches the
[Rust itk dependency](https://github.com/itk-rust/itk-rust) for N4. Build with
`cargo build --release --locked -p mri` and use the resulting binary.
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

### Correct a known bias field and clean a mask

`bias-correct` fits a multilevel N4 field in Rust. Use a mask of positive foreground intensities
when background noise is present. Fitting uses the selected region. The
estimated gain is divided out across the whole image.

```sh
mri fake --biased --shape 40,40,40 -o biased.nii.gz
mri threshold biased.nii.gz foreground.nii --cutoff 1
mri clean-mask foreground.nii clean.nii --largest --close-mm 1
mri bias-correct biased.nii.gz corrected.nii --mask clean.nii
mri stats corrected.nii --mask clean.nii
```

`--min-voxels 20` removes six-connected islands with fewer than 20 voxels.
Small regions may be meaningful. Inspect the result alongside the original.
Use `--field-only` with `bias-correct` to inspect the estimated gain.

### Match an existing reference grid

Given images already aligned in a common world space, choose the reference
grid and specify interpolation explicitly. Nearest neighbour preserves
discrete labels. Linear interpolation is for continuous intensities.
Resampling cannot estimate alignment between scans. Out-of-bounds samples
become zero.

```sh
mri resample labels.nii labels-aligned.nii --reference target.nii --method nearest
mri resample source.nii aligned.nii --reference target.nii --method linear
```

### Work with a 4D series

Recreate the [4D viewer demo](https://mri-rust.github.io/#viewer) with the
development build. The sphere reaches voxel (47, 32, 16) in frame 8 at 2 s.
Select that voxel in the demo and compare the graph with `series-info`.
The mean, population standard deviation and temporal signal-to-noise ratio
use every frame, independent of contrast and mask settings.

```sh
mri fake --moving --frames 16 --seed 42 --shape 64,64,32 -o moving.nii.gz
mri series-info moving.nii.gz --voxel 47 32 16
mri snapshot moving.nii.gz frame.png --frame 8 --slice 16 --window 0 200
```

To see where the sphere travelled, map each voxel's variation over time.
The stationary background has zero standard deviation. At voxel (47, 32, 16)
the map and the `series-info` report both give approximately 24.57.

```sh
mri temporal moving.nii.gz sd.nii.gz --stat std-dev
mri preview sd.nii.gz --slice 16
mri roi sd.nii.gz --from 47 32 16 --to 47 32 16 --json
```

Use `--stat mean` (the default), `min` or `max` for other summaries.
These maps compare the same voxel index across frames. Movement can
contribute to the result. No motion correction is applied.

To measure a region in the demo, choose **Start region** at the centre
(32, 32, 16), move the crosshair to (30, 30, 14) and choose **Measure**.
The plot shows the mean of all 27 voxels in each frame. Reproduce it
with the development CLI and save the selection as a 3D binary mask.

```sh
mri roi moving.nii.gz --from 32 32 16 --to 30 30 14 --mask-output box.nii.gz --json
```

For an example with a fixed structure and varying noise, omit `--moving`.

```sh
mri fake --frames 12 --seed 42 --shape 16,16,16 -o series.nii.gz
mri series-info series.nii.gz --voxel 8 8 8
mri frame series.nii.gz first.nii --index 0
mri denoise series.nii.gz denoised.nii.gz --patch 5
mri denoise series.nii.gz noise.nii --patch 5 --noise-only
```

For real diffusion data
use raw, unfiltered acquisitions before motion correction, interpolation or
smoothing. **MP-PCA is experimental.** Check residuals for lost structure.
The output keeps the input frame order. Pass `--bvals scan.bval --bvecs scan.bvec`
to `series-info` or `denoise` to validate FSL sidecars. Keep those sidecars
with the output yourself. See [MRtrix guidance](https://mrtrix.readthedocs.io/en/dev/dwi_preprocessing/denoising.html)
and [our algorithm and limits](spec/index.md#diffusion-series).

## Libraries

| Crate | Wrapper feature | Purpose |
| --- | --- | --- |
| [mri](mri/) | defaults | Library entry point and the installable `mri` command |
| [mri-core](mri-core/) | always available | Volumes, 4D series, geometry and checked indexing |
| [mri-nifti](mri-nifti/) | `nifti` | Read and write .nii and .nii.gz |
| [mri-process](mri-process/) | `process` | Intensity processing, mask operations, N4 integration, resampling and MP-PCA |
| [mri-render](mri-render/) | `render` | Slice and montage rendering, mask overlays and PNG export |
| [mri-fake](mri-fake/) | `fake` | Seeded phantoms, moving targets and quantitative tissue maps |
| [mri-flair](mri-flair/) | `flair` | Inversion recovery curves and synthetic FLAIR images |
| [mri-cli](mri-cli/) | `cli` | Argument parsing and command implementations |

The development wrapper enables all six features by default.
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

The crates.io 0.1.0 release supports single-file 3D scalar NIfTI-1 images.
The development branch also supports 4D series. The in-memory limit is
134,217,728 samples for a complete image or one frame. Streaming commands
such as `temporal`, `series-info` and `roi` accept up to 2,147,483,648
samples across frames. NIfTI output is float32 with spatial
calibration and, for 4D output, frame timing. Free text and extensions are
discarded. DICOM and raw scanner data are outside the current scope. See the [format and processing specification](spec/index.md).

The CLI runs locally. Images, filenames, and metadata may identify individuals.
Use synthetic data in examples, tests, bug reports, and screenshots. These
tools do not anonymize images and have no clinical validation.

## Development

- `cargo xtask ci` runs formatting, Clippy, unit, integration, and documentation tests and checks each feature separately.
- `cargo test -p mri-cli --test n4 -- --nocapture` reports the synthetic uniformity and contrast checks.
- `cargo test -p mri-process --test advanced` checks masks, spatial resampling, N4 inputs and MP-PCA against analytic fixtures and direct SVD.
- `cargo doc --workspace --no-deps` builds the API reference.
- `make site` checks and builds the [SvelteKit and Lily documentation](mri-rust.github.io/).
- `cargo xtask viewer` rebuilds the browser decoder after `rustup target add wasm32-wasip1`.
- [Packaging](packaging/README.md) describes builds, release artifacts and signing.

Licensed under the [MIT License](LICENSE.md).
