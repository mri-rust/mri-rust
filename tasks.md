# MRI Rust tasks

## Release 0.3.0

- [x] Merge the 0.2.1 help fix history, update all crate versions and
  verify the eight public Cargo packages, including `mri-render` and
  `mri-flair`. Keep the private `xtask` out of registry publication.
- [ ] Publish and install the crates.io release. Check the Cargo package
  versions, standalone CLI and wrapper against the release commit.
- [ ] Verify the GitHub release archives, Windows ZIP and Chocolatey
  package, both Debian packages, Scoop manifest and Homebrew formula
  against the published checksums. Update the tap and Scoop bucket.
- [ ] Deploy [GitHub Pages](https://mri-rust.github.io/) and verify the
  release links, local WebAssembly module and offline demo.
- [ ] Track [Chocolatey moderation](https://community.chocolatey.org/packages/mri)
  and [WinGet review](https://github.com/microsoft/winget-pkgs/pull/524769).
  Confirm installation from both public catalogs after approval.
- [ ] **Signed APT feed.** Select the project signing key and distribution
  URL, publish the fingerprint independently, upload signed indexes and
  verify `apt update` and `apt install mri` from a clean Debian system.
  Until then, install a checksummed local amd64 or arm64 release package.

## Pure Rust migration

Follow the [pure Rust requirement](spec/index.md#pure-rust-requirement).
The UI exception covers the viewer and documentation site.

- [x] **N4 in Rust.** Use the [itk workspace](https://github.com/itk-rust/itk-rust)
  with default features disabled for image storage and physical geometry.
  The current toolkit does not provide N4. Implement histogram sharpening,
  residual cubic B-spline fitting and multilevel convergence in `mri-process`.
  Keep the original mask validation, geometry and full-grid field export.
  The interpreter adapter and its CLI option have been removed.
- [x] **Rust tests.** Use synthetic inputs, hand-built headers, analytic
  ramps, known gains and direct SVD. The N4 CLI test clears PATH and
  checks uniformity, relative gain, field export and two-region contrast.
- [x] **Rust packaging.** Build archives, render manifests and validate
  release contents with `cargo xtask`. Use the platform package tools
  for Debian and Chocolatey. See [packaging](packaging/README.md).
- [x] **Tooling.** Run CI, APT and site publishing from the Rust task runner.
- [x] **Binary release dependency.** Include the Rust toolkit's license
  and notice in each distribution.
- [x] **Cargo release dependency.** Pin registry `itk` 0.1.0 without default
  features. Verify its source against the earlier Git dependency, check
  the notices and package the workspace with registry checksums.
- [ ] **Cross-platform checks.** Review the resolved feature tree, build
  scripts and linked libraries when dependencies change. Exercise all
  release platforms before tagging. Preserve independent reference data
  for future regression tests without requiring external interpreters.

## MRI processing assessment, 2026-12-31

**Recommendation.** Build a reproducible 3D intensity and mask workflow first.
Measure the selected region before and after each transform. Keep raw input
and spatial calibration intact. Keep all transforms opt-in. A normalization
that works for one sequence or downstream task may behave differently on
another, as illustrated by this [comparison across MRI protocols](https://pmc.ncbi.nlm.nih.gov/articles/PMC11842255/).

### Implemented on main after 0.1.0

Use `cargo xtask ci` for Rust tests. The comparisons below document the earlier independent validation.

- [x] **Region statistics.** A large background can dominate an average.
  Add voxel count, range, mean and population standard deviation for the
  whole volume or a supplied binary mask. Reject mismatched grids and
  empty regions. Compare with hand calculations and NumPy. See
  [FSL image statistics](https://fsl.fmrib.ox.ac.uk/fsl/docs/utilities/fslutils.html).
- [x] **Percentile scaling.** A few bright outliers can compress the
  contrast of the rest of an image. Offer explicit lower and upper
  percentiles, clip the tails, and test interpolated bounds against NumPy.
  Record the bounds used for reproducibility. See
  [TorchIO intensity rescaling](https://docs.torchio.org/latest/transforms/preprocessing/RescaleIntensity/).
- [x] **Region z-scores.** Calculate the mean and spread inside a mask
  and zero the background. Check for zero variance before writing. Keep
  min–max scaling as the default. See the [brain MRI normalization study](https://pmc.ncbi.nlm.nih.gov/articles/PMC7378556/).
- [x] **Binary mask quality checks.** Report counts alongside Dice and
  Jaccard overlap. Test identical, partial, disjoint, empty and shifted
  masks. These measures miss the distance between disjoint shapes. See
  [Taha and Hanbury on segmentation metrics](https://doi.org/10.1186/s12880-015-0068-x).
- [x] **Physical smoothing.** Request Gaussian width in millimetres so
  thick slices receive fewer voxel steps. Validate units, anisotropy and
  edges against [NiBabel](https://nipy.org/nibabel/reference/nibabel.processing.html)
  and [SciPy](https://docs.scipy.org/doc/scipy/reference/generated/scipy.ndimage.gaussian_filter.html).
  Warn that smoothing blurs boundaries and should be applied only to
  continuous intensities.

### Follow-up experiments completed on main, 2027-01-01

These are historical results from independent tools on synthetic fixtures.
The current [Rust tests](README.md#development) use analytic expectations
and known phantoms. No clinical performance is implied.

- [x] **N4 bias correction.** Added a known gain field to `mri-fake` and
  initially evaluated [SimpleITK N4](https://simpleitk.readthedocs.io/en/master/link_N4BiasFieldCorrection_docs.html).
  On the uniform ellipsoid the coefficient of variation fell from 0.15226
  to 0.00301. The Rust estimator reached 0.00299 and recovered a contrast
  of 1.5979 for a target of 1.6 on the two-region fixture.
- [x] **Mask cleanup and boundary evaluation.** Size filtering, largest
  component selection and physical closing are opt-in. The known cube
  with an island and hole matched the expected mask voxel for voxel.
  Symmetric boundary Hausdorff distance fell from 4.899 mm to zero.
  The Rust test checks the complete voxel mask.
- [x] **Resampling.** World-coordinate nearest and trilinear interpolation
  matched [NiBabel](https://nipy.org/nibabel/reference/nibabel.processing.html)
  on flipped and permuted axes, unequal spacing and partial coverage.
- [x] **4D and diffusion.** Added frame extraction, signal summaries,
  gradient checks and experimental MP-PCA. On a known rank-one signal
  with 12 frames, RMSE fell from 2.0011 to 0.6239 and estimated noise
  SD was 1.994 for a target of 2. See [MRtrix guidance](https://mrtrix.readthedocs.io/en/dev/dwi_preprocessing/denoising.html).

### Fluid-attenuated inversion recovery

- [x] **FLAIR simulation.** Implement the ideal finite-TR magnitude model
  and analytic null in `mri-flair`. Synthesize from matched quantitative
  maps, provide a deterministic phantom and compare against independent
  powers-of-two calculations. Verify map synthesis reproduces the direct
  phantom. See the [model and references](spec/index.md#flair-simulation).
- [x] **Interactive FLAIR comparison.** Use the Rust model in WebAssembly.
  Keep a fixed display window and reference, show compartment signals and
  reproduce the chosen inversion time with the CLI. Test offline operation.
- [x] **Partial inversion and recovery curves.** Add a uniform inversion
  factor with perfect inversion as the default. Compare signed signal
  against independent longitudinal recovery steps. Verify that the
  analytic null can fall between samples and that the viewer reproduces
  `mri flair sweep` while holding TI fixed or recalculating it.
- [x] **Phantom comparison workflow.** `mri flair compare` reads a
  two-column table or streams masked NIfTI frames. Estimate a common
  scale from calibration delays only and report residuals at held-out
  delays. Check repeat isolation, analytic values, input integrity and
  offline agreement between the browser example and the CLI.
- [x] **Leave-one-TI-out comparison.** Fit a scale for each excluded delay,
  keep repeats together and pool errors across individual observations.
  Compare with explicit holdouts and hand calculations. Test the 4,096-row
  limit, extreme magnitudes, masked frame streams and offline viewer.
- [ ] **Measured FLAIR validation.** Compare predicted residual fluid
  signal against independent phantom measurements with known T1, T2,
  inversion factor and timings. Allow for a common signal scale and
  quantify residuals at held-out delays. Assess tissue-dependent inversion
  and echo trains before supporting scanner-specific protocols.

### Further validation

- [ ] Check mask sensitivity and larger fields of view for N4. Compare the
  recovered field up to global scale on synthetic scans with multiple tissues.
- [ ] Benchmark overlapping patches on larger diffusion datasets. Compare
  held-out residuals and runtime with MRtrix, including spatially varying
  noise. Keep the experimental label until the comparison is complete.
- [x] **Streaming series.** Separate aggregate and in-memory limits.
  Stream voxel signals, regional means and temporal maps. Test a
  1,025-frame series of 134,348,800 samples with a scaled marker in its
  last voxel. Run `cargo test --release -p mri-cli --test temporal`.
  Check that a late checksum failure leaves no output.

## Ideas from the VoxBox review

Reviewed the public feature description for [VoxBox 0.6.0 on crates.io](https://crates.io/crates/voxbox/0.6.0)
on 2026-12-31. The priorities, package boundaries, proposed commands, and
acceptance checks below are specific to MRI Rust. No VoxBox code, tests,
assets, or dependencies are incorporated. Implement independently from
format specifications and our own synthetic fixtures.

**Recommendation.** Start with machine-readable inspection and reliable
spatial coordinates. These improve the existing CLI immediately and give
future viewers, masks, and exports a common interpretation of voxel positions.
The 0.1.0 `info` command computes statistics over a complete 3D image. The website
previews one fixed synthetic volume. That release cannot compare two scans or inspect a dataset without loading voxel values.

### First milestone — inspect and verify a volume

- [x] **Header inspection and JSON output** (`mri-nifti`, `mri-cli`).
  Added `mri info --header-only --json` for 3D and 4D files. Tests cover
  header-only fixtures with no payload, scaled integer data, timing, JSON
  fields, free-text exclusion and the existing plain-text report.
- [x] **Voxel and world coordinates** (`mri-process`, `mri-cli`).
  `mri coords` shares transform selection with resampling. It converts both
  ways in millimetres and reports obliquity, unknown orientation and
  maximum sform/qform separation. Tests use independent reference points.
- [x] **Asymmetric phantoms** (`mri-fake`, `mri-cli`).
  `mri fake --landmark` sets a single marker on a permuted, anisotropic grid.
  Tests check world position after conversion and thresholding and compare
  all other intensities against the original seeded generator.
- [x] **Slice and montage export** (`mri-render`, `mri-cli`).
  `mri snapshot` supports anatomical and native views, physical aspect
  ratio, 4D frame selection and shared intensity limits. Tests decode
  PNGs and check landmark pixels. Core-only builds exclude PNG.

### Next — compare images and masks

- [x] **Linked views** (website and `mri-render`).
  The synthetic preview links axial, coronal, and sagittal crosshairs,
  voxel and RAS coordinates, original intensity, mask display and CLI
  examples. Browser tests cover keyboard, zoom, edge slices and touch.
- [x] **Mask alignment** (`mri-process`, `mri-render`, `mri-cli`).
  `snapshot --mask` rejects mismatched grids and nonbinary masks.
  Tests explicitly resample a translated mask with nearest neighbours
  and verify the label set, outside padding and overlay pixels.
- [x] **Batch quality checks.** `mri batch` streams frames and writes JSON
  Lines plus optional axial contact sheets at a fixed RAS point. Check
  duplicate basenames, filename opt-in, missing files, axis permutations,
  reflected grids, late checksum errors and failed tile positions.
- [x] **Terminal preview.** `mri preview` reuses snapshot rendering with
  area-weighted ASCII cells and mask markers. Check narrow terminals,
  redirected output, tile isolation and early pipe closure. The command
  leaves terminal settings untouched.

### Larger investigations

- [x] **4D time series.** Bound full-series reads and support individual
  frame extraction. Report temporal signal-to-noise as undefined for zero
  variance. Label missing time units explicitly.
- [x] **4D playback.** Open local series, scrub linked views and play
  with recorded timing or a labelled preview rate. Recreate the synthetic
  moving sphere with `mri fake --moving --frames 16 --shape 64,64,32 --seed 42`.
- [x] **Voxel signal plot.** Linked the signal graph to the voxel and
  playback frame. Test direct jumps to extrema, constant and signed signals,
  unknown timing and 32,767-frame series. The viewer and `series-info --voxel`
  share Rust statistics.
- [x] **Box regions.** Measure inclusive voxel boxes on 3D and 4D images,
  export a 3D mask from `mri roi` and plot regional means in the viewer.
  Check reversed corners, reflected and tilted grids, and offline agreement
  between Rust and WebAssembly across all frames.
- [ ] **BIDS and diffusion metadata**. Resolve inherited
  sidecars. Gradient counts and directions are now checked against frames. Test conflicting
  metadata, missing fields, and coordinate conventions. Expose an allowlist
  of fields in reports.
- [ ] **Additional formats**. Prioritize a DICOM series reader as an optional
  crate. Start with uncompressed single-frame MR slices, group by series,
  and sort by spatial position. Reject mixed orientations, duplicate slices,
  and unsupported encodings. Use synthetic fixtures and test that identifiers
  never reach diagnostics. Evaluate NIfTI-2, MGH/MGZ, NRRD, and MRtrix
  separately based on actual interoperability needs.
- [x] **Local browser inspection**. Rust WebAssembly decodes bounded 3D and 4D
  NIfTI files in a worker. Offline browser tests verify a permuted,
  reflected landmark, coordinate readout, no network requests or saved
  browser state, and no filename in the URL or page.
- [x] **Oblique browser views**. Tilted grids use native I, J and K planes.
  Rust applies the full affine for each selected voxel. Test a tilted
  landmark and reject shear and missing transforms.
- [x] **Local display contrast**. Apply a shared black and white window
  in Rust across all views. Test clipping, reset and mask independence.

### Defer

Keep hosted data access and shareable patient-image links out of the static
documentation site. Those features would require separate decisions about
authorization, data retention, and what can appear in logs and browser history.
