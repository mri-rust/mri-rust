# MRI Rust tasks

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

### Follow-up experiments

- [ ] **Bias field correction.** Intensity scaling cannot remove a spatial
  gain gradient. Extend `mri-fake` with a known smooth multiplicative field
  and a uniform foreground. Benchmark an opt-in N4 integration against
  [SimpleITK](https://simpleitk.readthedocs.io/en/master/link_N4BiasFieldCorrection_docs.html).
  Measure recovery of the known field and preservation of tissue contrast.
- [ ] **Mask cleanup and boundary evaluation.** Compare connected-component
  filtering and physical-radius closing on synthetic masks with holes and
  disconnected islands. Include small valid components and measure surface
  distances as well as overlap. Avoid automatic cleanup of user masks.
- [ ] **Resampling.** After voxel/world coordinate tests, evaluate nearest
  neighbour sampling for labels and linear interpolation for intensities.
  Verify landmark position, axis order and field-of-view coverage against
  [NiBabel resampling](https://nipy.org/nibabel/reference/nibabel.processing.html).
- [ ] **Diffusion denoising.** Defer until 4D frames and gradients are
  supported. Evaluate noise estimates on repeated synthetic acquisitions
  before any interpolation or smoothing, following the [MRtrix guidance](https://mrtrix.readthedocs.io/en/dev/reference/commands/dwidenoise.html).
  Do not market a spatial blur as diffusion noise correction.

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
  Define how to choose between qform and sform, report disagreements and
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
  Later support explicit resampling through world coordinates with nearest
  neighbour sampling for discrete labels. Check a translated landmark,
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

- [ ] **4D time series**. Prototype bounded frame reads and a separate time
  axis without changing the 3D Volume contract. Use a synthetic signal with
  known mean and variance. Define behavior for zero variance and missing
  time units before adding playback or temporal signal-to-noise summaries.
- [ ] **BIDS and diffusion metadata**. After frame support, resolve inherited
  sidecars and validate gradient counts against frames. Test conflicting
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
