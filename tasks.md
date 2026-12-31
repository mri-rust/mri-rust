# MRI Rust tasks

## Ideas from the VoxBox review

Reviewed the public feature description for [VoxBox 0.6.0 on crates.io](https://crates.io/crates/voxbox/0.6.0)
on 2026-12-31. The priorities, package boundaries, proposed commands, and
acceptance checks below are specific to MRI Rust. No VoxBox code, tests,
assets, or dependencies are incorporated. Implement independently from
format specifications and our own synthetic fixtures.

**Recommendation.** Start with machine-readable inspection and reliable
spatial coordinates. These improve the existing CLI immediately and give
future viewers, masks, and exports a common interpretation of voxel positions.
Our current `info` computes statistics over a complete 3D image. The website
previews one fixed synthetic volume. Neither can yet compare two scans or
inspect a dataset without loading voxel values.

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
