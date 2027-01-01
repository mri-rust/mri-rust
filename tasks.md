# MRI Rust tasks

## Pure Rust migration

The [pure Rust requirement](spec/index.md#pure-rust-requirement) applies
to new work immediately. The current development branch still has the
following gaps, in recommended order of work.

1. [ ] **Capture reference tests in Rust** (medium). Port the cases in
   `bin/test-nibabel`, `bin/test-processing` and `bin/test-advanced` to
   Cargo integration tests. Preserve small independent fixtures, expected
   values, provenance and tolerances. Check NIfTI scaling and orientation,
   masked statistics, smoothing, masks, resampling, timing and denoising.
   Avoid generating expected values with the implementation under test.
2. [ ] **Replace the N4 estimator in `mri-process`** (medium for integration,
   large for a new implementation). Only `bias-correct` launches Python.
   Keep Rust's input checks, mask selection, geometry and `correct_bias`.
   Expose `n4_field(image: &Volume, mask: Option<&Volume>)` returning
   `Result<Volume, ProcessError>`. Preserve `--mask` and `--field-only`.
   - First test the [sitk Rust crate](https://docs.rs/sitk/latest/sitk/)
     and its [N4 filter](https://docs.rs/sitk/latest/src/sitk/filters/n4_bias_field.rs.html).
     Verify licensing, pure Rust dependencies, supported targets, memory
     use and access to the full log field, including outside the mask.
     A corrected image alone cannot recover gains at zero-valued voxels.
   - If unsuitable, implement [N4](https://pmc.ncbi.nlm.nih.gov/articles/PMC3071855/)
     in Rust using masked log intensities, histogram sharpening, multilevel
     cubic B-spline fitting of residuals, convergence checks and full-grid
     gain evaluation. Test anisotropic spacing and bound working memory.
   - On the existing 40³ biased phantom, require foreground coefficient
     of variation to fall by more than half and background to stay zero.
     On the two-region fixture require a corrected ratio within 0.08 of
     1.6. Compare known gains up to global scale and check that division
     by the exported field reproduces the corrected image.
   - Remove `n4.py`, subprocess I/O, the direct `bytemuck` dependency used
     for buffer transfer, `--python`, interpreter errors and setup instructions.
3. [ ] **Move distribution tooling to a Rust `xtask`** (medium). Replace
   `bin/package`, `bin/test-packages`, Python setup and JSON validation in
   `.github/workflows/packages.yml`. Test archive contents, executable bits,
   checksums, manifest URLs and native package metadata on release targets.
   Move shell logic in `bin/ci`, `bin/apt-repo`, `bin/test-apt` and
   `bin/publish-pages` into Rust. Keep platform commands and CI entry
   points limited to invoking the toolchain and distribution services.
4. [ ] **Verify across platforms** (small initial audit, ongoing). Review
   `cargo tree --locked --workspace --all-features --target all -e features`,
   including build dependencies. Check build scripts and linked libraries
   separately. Run CLI smoke tests including N4, integration tests and
   packaging on Linux, macOS and Windows without Python or C/C++ backends.

## MRI processing assessment, 2026-12-31

**Recommendation.** Build a reproducible 3D intensity and mask workflow first.
Measure the selected region before and after each transform. Keep raw input
and spatial calibration intact. Keep all transforms opt-in. A normalization
that works for one sequence or downstream task may behave differently on
another, as illustrated by this [comparison across MRI protocols](https://pmc.ncbi.nlm.nih.gov/articles/PMC11842255/).

### Implemented on main after 0.1.0

Use `bin/ci` for Rust tests and `uv run --with nibabel --with scipy python bin/test-processing` for the independent comparisons.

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

Reproduce these synthetic checks with `bin/test-advanced` using the
[development instructions](README.md#development). Numbers below are
fixture results, with no clinical performance claims.

- [x] **N4 bias correction.** Added a known gain field to `mri-fake` and
  integrated [SimpleITK N4](https://simpleitk.readthedocs.io/en/master/link_N4BiasFieldCorrection_docs.html).
  Compare a direct ITK file-based fit to the CLI adapter. On the uniform
  ellipsoid the coefficient of variation fell from 0.15226 to 0.00301.
  A second two-region fixture recovered 1.5979 for a target ratio of 1.6.
- [x] **Mask cleanup and boundary evaluation.** Size filtering, largest
  component selection and physical closing are opt-in. The known cube
  with an island and hole matched the expected mask voxel for voxel.
  Symmetric boundary Hausdorff distance fell from 4.899 mm to zero.
  The distance measurement lives in the validation script.
- [x] **Resampling.** World-coordinate nearest and trilinear interpolation
  matched [NiBabel](https://nipy.org/nibabel/reference/nibabel.processing.html)
  on flipped and permuted axes, unequal spacing and partial coverage.
- [x] **4D and diffusion.** Added frame extraction, signal summaries,
  gradient checks and experimental MP-PCA. On a known rank-one signal
  with 12 frames, RMSE fell from 2.0011 to 0.6239 and estimated noise
  SD was 1.994 for a target of 2. See [MRtrix guidance](https://mrtrix.readthedocs.io/en/dev/dwi_preprocessing/denoising.html).

### Further validation

- [ ] Check mask sensitivity and larger fields of view for N4. Compare the
  recovered field up to global scale on synthetic scans with multiple tissues.
- [ ] Benchmark overlapping patches on larger diffusion datasets. Compare
  held-out residuals and runtime with MRtrix, including spatially varying
  noise. Keep the experimental label until the comparison is complete.
- [ ] Add chunked series processing above the current aggregate sample cap.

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

- [ ] **Header inspection and JSON output** (`mri-nifti`, `mri-cli`, small).
  Add `mri info --header-only --json` for scripts that need dimensions,
  datatype, spacing, units, and transform codes. Separate header parsing
  from voxel decoding. Prove that a header-only read stops before voxel data,
  excludes paths and free text by default, and reports no intensity statistics.
  Test the JSON schema and preserve the existing plain-text output.
- [ ] **Voxel and world coordinates** (`mri-core`, medium).
  The library now prefers sform and supports both conversions. Report disagreements and
  oblique axes, and convert both ways with explicit spatial units. Report
  unknown orientation when neither transform is usable. Check flipped,
  permuted, anisotropic, and singular cases against independent reference
  points. A round trip alone could hide a left-right reversal.
- [ ] **Asymmetric phantoms** (`mri-fake`, small).
  Add a labelled landmark on one side, unequal spacing, and a known affine.
  Keep existing seeded output stable. Verify that the landmark survives
  conversion and thresholding at the same world position.
- [ ] **Slice and montage export** (optional `mri-render`, `mri-cli`, medium).
  Use the spatial tests above to define `mri snapshot` for a slice or
  evenly spaced grid of slices. Respect physical aspect ratio and allow
  explicit display limits. Verify pixel locations, dimensions, and grayscale
  values on asymmetric fixtures. Keep image codecs out of core-only builds.

### Next — compare images and masks

- [ ] **Linked views** (website and `mri-render`, medium).
  Expand the existing synthetic preview to axial, coronal, and sagittal
  views sharing one voxel selection. Show voxel indices, coordinates, and
  intensity. Test keyboard navigation, zoom, edge slices, and small screens.
- [ ] **Mask alignment** (`mri-process` and `mri-render`, medium).
  Start with a translucent same-grid mask and reject geometry mismatches.
  Use the implemented nearest-neighbour resampling for discrete labels. Check a translated landmark,
  out-of-bounds samples, and preservation of the input label set.
- [ ] **Batch quality checks** (`mri-cli`, medium).
  Generate deterministic JSON Lines summaries and optional contact sheets
  for several inputs. Keep a fixed world location when comparing volumes.
  Test duplicate basenames, unreadable files, partial failures, bounded
  memory, and explicit opt-in for filenames in reports.
- [ ] **Terminal preview** (optional CLI feature, medium).
  Evaluate a simple text-mode preview over SSH before adding terminal-specific
  graphics. Reuse slice rendering. Test narrow terminals, redirected output,
  and restoring terminal state on cancellation.

### Larger investigations

- [x] **4D time series.** Bound full-series reads and support individual
  frame extraction. Report temporal signal-to-noise as undefined for zero
  variance. Label missing time units explicitly.
- [ ] **4D playback.** Add a frame selector and timing-aware playback
  to the website after extending the synthetic preview.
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
- [ ] **Local browser inspection**. Evaluate bounded in-browser decoding
  after the synthetic viewer has spatial tests. Verify that loading a local
  fixture causes no uploads, persistent storage, or filename in the URL.

### Defer

Keep hosted data access and shareable patient-image links out of the static
documentation site. Those features would require separate decisions about
authorization, data retention, and what can appear in logs and browser history.
