# MRI volume and CLI behavior

## Pure Rust requirement

All MRI crates, CLI commands, examples, tests, benchmarks, build scripts
and project-owned packaging and release logic must be **pure Rust**.
No Python, C, C++ or other implementation languages. This applies to
optional features and transitive dependencies on every supported target.
Do not embed interpreters, invoke foreign implementations as subprocesses,
use native library bindings or compile bundled non-Rust code. Keep
`unsafe_code = "forbid"` in workspace crates.

The Rust toolchain, platform linker and ordinary OS services used through
Rust APIs are platform infrastructure. CI configuration and package-manager
manifests may use their required formats.

Viewer UI/UX and the documentation site may use **SvelteKit 3**,
**TypeScript 7.1** and **LilyDesignSystem**. This exception covers
presentation and interaction, including image display, navigation and
controls. MRI file I/O and processing algorithms remain pure Rust.

If a feature outside this exception needs another language, assess it **before
adoption**. Record the missing capability, affected targets, existing
pure Rust options and their limitations in [tasks.md](../tasks.md).
Recommend a Rust rewrite with its API, dependencies, effort, risks and
acceptance tests. Defer the feature if no pure Rust solution is ready.
An assessment does not authorize a non-Rust fallback.

Verify compliance by reviewing the resolved dependency features, build
scripts and native linkage for each target. Exercise builds, tests,
commands and package generation without Python or a native MRI backend.
See the [migration checklist](../tasks.md#pure-rust-migration) for validation
coverage and remaining work.

## Volume and command conventions

- A Volume is a 3D grid. A Series adds a fourth axis of 3D frames. Both use float32 intensities. Each
  dimension is in 1–32767. A complete in-memory image or single frame
  holds at most 134,217,728 samples. Larger series can be streamed.
  Values are stored at `x + width * (y + height * z)`. Indexing starts at zero.
- The reader accepts single-file [NIfTI-1](https://afni.nimh.nih.gov/pub/dist/doc/nifti/nifti1_h.pdf)
  with three or four dimensions, signed or unsigned 8/16/32/64-bit integer or 32/64-bit
  floating-point samples, and either byte order. The voxel offset must be an
  integer from 352 through 16 MiB. The input stream must end after the voxel array.
  The filename must end in `.nii` or `.nii.gz`. The latter selects gzip.
- The reader uses the nifti crate to convert scaled intensities to float32.
  Float64 and large integers can lose precision. The writer uses float32,
  unit slope, and zero intercept. Spacing, spatial units, qform and sform
  fields are carried through. Format conversion does not resample or reorient.
  Output uses a temporary file in the destination directory and refuses
  existing paths. Conversion drops extensions and free text. Series preserve timing.
- `stats` returns the minimum, maximum, and arithmetic mean over all voxels.
  `normalize` maps the minimum to zero and the maximum to one. Constant
  images become zero. `threshold` returns a float32 mask with one at or
  above the cutoff and zero below. These operations reject nonfinite inputs
  before mutating an image. Geometry remains unchanged.
- `fake` builds a synthetic pattern from nested ellipsoids, cavities, and
  deterministic uniform noise. The default shape is 128 × 128 × 64 with
  1 mm spacing, seed zero and output `phantom.nii.gz`. No external data
  or random device is needed to generate the values.
- Running `mri` without arguments prints the same help as `mri --help`.
  A bare `mri fake` prints `mri fake --help` to standard output and
  exits successfully without creating a file. Supply an option such as
  `mri fake -o phantom.nii.gz` to generate an image with the default settings.
  CLI status codes are 0 for success or help, 1 for execution failures,
  and 2 for argument parsing errors. `info` prints dimensions, spacing, minimum,
  maximum, and mean to standard output. File-writing commands are quiet
  on success unless the caller requests a report. Errors go to standard error.

## Inspection and JSON reports

- `mri_nifti::read_header` and `mri info --header-only` inspect the first
  348 decoded bytes of a 3D or 4D input. Validate format, dimensions,
  streaming sample limits, datatype, bit depth and voxel offset.
  Do not require or validate extension bytes, voxels or a gzip trailer.
  Compressed input can buffer additional compressed bytes. For 3D files,
  `read_with_header` returns the metadata and scaled volume in one pass.
- `--json` emits one newline-terminated object on success. Invalid images
  and argument errors produce no JSON. Preserve the existing plain-text
  reports by default. Exclude filenames and free-text header fields.
- `info` reports `shape` in x, y, z and optional frame order, `datatype`
  before scaling, three spatial `spacing` values, `units`, `qform_code`
  and `sform_code`. Full 3D inspection adds `stats` with scaled `min`,
  `max` and `mean`. Header-only inspection omits `stats`. Four-dimensional
  headers add `timing` with `step`, `offset` and `units`. Nonfinite header
  numbers become JSON null.
- `stats` and `overlap` use the same keys and values as their text reports.
  `series-info` reports `shape` and `timing`. With gradient sidecars it
  adds `gradients` and `low_b_frames`. With a requested `voxel` it returns
  those indices, `signal`, `mean`, `std_dev` and `tsnr`. Zero variance
  gives JSON null for `tsnr`.

## FLAIR simulation

[Fluid-attenuated inversion recovery](https://en.wikipedia.org/wiki/Fluid-attenuated_inversion_recovery)
uses an inversion delay to suppress fluid signal. The Rust implementation
simulates one spin echo. The default of perfect inversion follows the finite-TR
approximation in [Mathews et al., equation 2](https://mriquestions.com/uploads/3/4/5/7/34572113/mathews-et-al-1999-brain-gadolinium-enhanced-fast-fluid-attenuated-inversion-recovery-mr-imaging.pdf#page=7)
and the [magnitude convention in equation 8](https://pmc.ncbi.nlm.nih.gov/articles/PMC11118255/).

For partial inversion, use a uniform factor δ with
`Mz(after) = −δ × Mz(before)`. This follows the inversion factor
convention of [Kellman et al.](https://pmc.ncbi.nlm.nih.gov/articles/PMC3775900/).
The related efficiency convention is `e = (1 + δ) / 2`. The CLI takes δ.
Assume zero longitudinal magnetization after excitation. The fraction
recovered before the next inversion is `1 − exp(−(TR − TI)/T1)`.
Apply the inversion factor, allow recovery for TI and apply echo decay.

```text
recovery = 1 − (1 + δ) exp(−TI/T1) + δ exp(−TR/T1)
signed_signal = PD × recovery × exp(−TE/T2)
signal = |signed_signal|
TI_null = −T1 × ln((1 + δ exp(−TR/T1)) / (1 + δ))
```

- All times are milliseconds. TR is repetition time, TI inversion time and
  TE echo time. Use finite positive times with TI + TE < TR. For very long
  TR relative to T1 the null approaches T1 × ln(1 + δ). Use `exp_m1` and
  `ln_1p` in float64 to reduce cancellation for long T1.
- The example defaults are TR 9,000, TE 100 and a target T1 of 4,000,
  giving TI ≈ 2,371.76. Override the target with `--null-t1-ms` or choose
  `--ti-ms` directly. The two options are mutually exclusive.
- `--inversion-factor` accepts finite values in (0, 1]. The default 1
  selects `ideal_ir_magnitude`. Smaller values select `partial_ir_magnitude`.
  Zero would saturate the magnetization and has no positive inversion null.
  Pass `--ti-ms` to hold the delay fixed. Otherwise recalculate the delay
  using the factor and target T1. Reports include `model` and `inversion_factor`.
- `mri flair signal` reports `signed_signal`, its magnitude `signal`, and
  the simulation inputs. A negative signed value precedes the zero crossing.
- `mri flair sweep` evaluates one tissue over `--range-ms START END`.
  Both limits must be valid inversion times and START must precede END.
  Choose 2–4,096 evenly spaced points with `--samples`. The default grid
  includes both endpoints from 500 through 4,000 ms in 10 ms steps.
  Each JSON entry in `samples` includes `ti_ms`, `signed_signal` and
  `signal`. The analytic `null_ti_ms` uses the supplied tissue T1 and
  is independent of the grid. `null_in_range` includes both endpoints.
  Return null and false respectively for zero density or if the calculated
  null cannot fit the sequence timings.
- Map synthesis always produces magnitude images.
  `mri flair synthesize` reads co-registered 3D **quantitative** T1 and T2
  maps in milliseconds. Optional PD is finite, nonnegative relative proton
  density. Default to one in tissue. Both relaxation times zero denote
  background and require zero PD if supplied. Reject other nonpositive or
  nonfinite relaxation times and all mismatched grids. Preserve spatial
  metadata. Write float32 magnitude in density units without normalization.
  `--report` prints the model and timings after a successful write.
- `mri fake --flair` and `mri fake --map t1|t2|pd` share a noise-free
  geometric phantom. The table contains illustrative constants for tests.
  The [interactive example](https://mri-rust.github.io/#flair) uses the
  central axial slice, a common 0–0.5 window and a 1,000 ms reference
  with perfect inversion. Changing the factor holds the full precision TI
  fixed. **Null fluid** retunes the delay. The graph shows signed fluid
  signal and the readouts below the TI slider show compartment magnitudes.

| Compartment | T1 (ms) | T2 (ms) | Relative PD |
| --- | ---: | ---: | ---: |
| Fluid cavities and shell | 4000 | 2000 | 1.00 |
| Inner tissue | 900 | 75 | 0.75 |
| Outer tissue | 1400 | 100 | 0.85 |
| Long-T2 focus | 1700 | 220 | 0.95 |

This experimental model applies one factor across all tissues and voxels.
It omits echo trains, flow, field variation, noise and partial volume effects.
The tests use analytic and synthetic fixtures. Measured phantom validation
is still pending. Ordinary weighted
scans cannot be substituted for quantitative maps. The simulation does
not identify pathology, estimate scanner settings or predict clinical
performance. The example timings are for the synthetic phantom only.

## Phantom comparisons

`mri flair compare` checks predictions for a homogeneous compartment with
known T1 and T2. Use the same TR, TE, inversion factor and intensity scale
for every observation. Supply the actual parameters for measured data.
Choose held-out delays before evaluating the model. Adjusting the model
based on held-out errors makes that comparison exploratory.

- Accept 2–4,096 measurements. `--table PATH` takes a UTF-8 table up to
  256 KiB. Use `-` for stdin. Each nonblank line has two whitespace-separated
  numbers, TI in milliseconds and a finite nonnegative magnitude. Omit a
  header and any identifying text.
- Alternatively, take one or more 3D or 4D NIfTI files in argument order.
  Require `--mask` and `--ti-ms`. Stream frames in stored order and use
  one explicit comma-separated TI per frame. Ignore fourth-axis timing
  for this purpose. Require the same grid and geometry as a nonempty
  binary 3D mask. Reject nonfinite samples and negative selected values.
  Use the arithmetic mean inside the mask for each observation. Emit the
  report only after processing the complete inputs and checking integrity.
- Choose exactly one evaluation mode. `--hold-out-ms` selects one or more
  distinct, comma-separated delays.
  Match TI by exact numeric equality in milliseconds. Every listed delay
  must occur, and all its repetitions belong to the held-out set. Leave
  at least one calibration delay. Each observation has equal weight.
- `--leave-one-ti-out` requires at least two distinct delays. For each
  distinct TI, exclude every observation at that TI, fit the scale to
  the remaining measurements and predict the excluded observations.
  Combine sums over disjoint calibration groups so a large excluded
  measurement cannot affect the fit. Fail the entire comparison if any
  fit is unidentifiable. Read each image frame only once.
- Let x be the model magnitude at unit density and y the measurement.
  Fit one positive scale through the origin using only calibration rows,
  `scale = sum(x × y) / sum(x²)`. Reject an unidentifiable fit, including
  a peak calibration magnitude at or below 64 times float64 machine
  epsilon in the unit-density model. The scale combines density and gain.
  With fixed TE, it can also absorb errors in the T2 decay factor. This
  comparison cannot independently validate T2 or estimate proton density.
- The JSON includes sequence parameters, the model's analytic
  `null_ti_ms`, and `mask_voxels` (null for tables). Each entry in
  `samples` reports its zero-based index, TI, observed value, prediction,
  whether it was held out, and residual `observed − predicted`.
  Error summaries report count, mean signed error (`bias`), mean absolute
  error (`mae`) and root mean square error (`rmse`).
  Errors use the original measurement units. Omit paths and header text.
- Explicit holdouts report `scale`, `calibration` and `held_out`. With
  `method` set to `leave_one_ti_out`, report `folds` in ascending TI order.
  Each fold has `ti_ms`, `scale` and its own `held_out` summary. Omit the
  global scale and calibration summary. Preserve input order in `samples`
  and mark every prediction as held out. Compute the overall `held_out`
  errors across individual residuals, giving each repeat equal weight.
  Folds share calibration data, so their errors can be correlated.

The [browser table](../mri-render/examples/flair.tsv) uses the synthetic
fluid compartment, inversion factor 0.80, TR 9,000 ms and TE 100 ms.
Multiply simulated magnitudes by 1,000 and round to the nearest integer.
The initial holdouts are 1,500, 2,000 and 3,000 ms. This example tests
the software and cannot establish agreement with a physical phantom.

## Batch quality checks

- `mri batch` takes one or more files and prints a JSON line per input.
  Preserve argument order and duplicates. Include zero-based `index` and
  `ok`. Omit paths, descriptions and raw error messages. Only
  `--include-filenames` adds the basename, which can contain identifiers.
- Success includes the `info` header fields and dominant `orientation`
  or null. By default, read one frame at a time under the streaming
  limit. Validate the complete payload and gzip trailer before reporting success.
  Use Welford's algorithm across all scaled samples to report `stats` with
  `count`, `min`, `max`, `mean` and population `std_dev`.
  `--header-only` skips payload checks, statistics and world sampling.
- `--world-mm X Y Z` reports the RAS point, nearest `voxel` and its
  `signal` across all frames. Use nearest resampling's centre bounds and
  tie rules. Inputs must already share a world space. No registration occurs.
- `--sheet FILE.png` requires a point. Place up to 256 axial tiles in input
  order across rows, with the column count rounded up from the square root
  of the input count. Each 257 × 257 tile has a one-pixel border, R to the
  right, A up, the specified point in the centre and black outside the scan.
  `--pixel-mm` defaults to 1. `--frame` selects the zero-based `sheet_frame`
  (default 0). Use each selected frame's intensity range unless a common
  `--window LOW HIGH` is supplied. Never overwrite an existing PNG.
- Failed inputs report an `error` code and get an X on the sheet. Codes
  include `not_found`, `permission_denied`, `invalid_image`, `nonfinite`,
  `invalid_geometry`, `outside_image` and `frame_out_of_range`. Continue
  to the next input and return status 1 if any failed.

## Region processing on main

- All operations reject nonfinite intensities before mutation and preserve
  the input geometry. Masks contain only 0 and 1. Shape and every field
  in `Geometry` must compare equal, including unused transform fields.
  Matching metadata alone cannot establish anatomical registration.
- `stats` on the command line and `region_stats` in Rust select the whole
  volume by default. With a mask, only voxels under a one contribute.
  An empty region fails. Statistics include count, minimum, maximum,
  mean, and population standard deviation (denominator N).
- `normalize_with` and CLI `normalize` fit and transform the selected
  region. Values outside it become zero. The default min–max mode maps a
  constant region to zero. `--zscore` subtracts the region mean and divides
  by its population standard deviation, rejecting zero variance.
  `--percentiles LOW HIGH` requires 0 ≤ LOW < HIGH ≤ 100 and uses
  linear interpolation at zero-based rank (N − 1) × p / 100. The resulting
  intensity bounds map to zero and one, with clipping beyond them.
  Equal intensity bounds are an error in percentile mode. This mode needs
  one extra float32 value per selected voxel. The CLI flags are mutually
  exclusive. `--report` prints the input bounds or mean and deviation
  after the output is saved.
- `overlap` reports both foreground counts, intersection and union counts,
  Dice (twice the intersection divided by the sum of counts) and Jaccard
  (intersection divided by union). A single empty mask scores zero.
  Both empty is an error.
- `smooth` takes a positive finite full width at half maximum in millimetres.
  Use the lengths of the active sform columns, or header spacing when
  sform is absent. Convert metres, millimetres or micrometres to millimetres.
  Reject unknown units, nonpositive or nonfinite lengths and shear
  (absolute cosine between axes above 1e-5). For each nonsingleton axis,
  sigma in voxels is FWHM / (sqrt(8 ln 2) × axis length in mm). Sample a
  normalized Gaussian to radius round(4 × sigma), with half values rounded
  up. Reject radii above 128 voxels before filtering. Use reflected edges
  with repeated endpoints, float64 sums and float32 output after each axis.

## Field correction and masks

- `fake --biased` creates a uniform ellipsoid of intensity 100 before
  multiplication by exp(0.35x − 0.15y + 0.1z²), evaluated at voxel centres
  normalized to the interval [−1, 1] on each axis. Background is zero.
- `bias-correct` must estimate the [N4 bias field](https://pmc.ncbi.nlm.nih.gov/articles/PMC3071855/)
  in process with pure Rust. Use iteration limits 30, 20 and 10 on the
  full input grid. Use one, two and four cubic B-spline cells per axis
  on successive levels. Sharpen the selected log-intensity histogram
  (200 bins, Gaussian FWHM 0.15, Wiener noise parameter 0.01), fit
  residuals and subtract each increment across the grid. Stop a level
  when the coefficient of variation of the incremental correction falls
  below 0.001. Constant foreground gives unit gain. Fit on positive
  intensities or an explicit matching binary mask containing
  only positive samples. Reject empty regions, nonfinite intensities,
  singleton axes and invalid spacing. Use the same physical axis lengths
  as smoothing. Exponentiate the fitted log field on the original grid
  to obtain float32 gains. Reject nonpositive or nonfinite gains.
  Divide the entire image by this field,
  or save the field with `--field-only`. N4 does not fix absolute scaling.
- `clean-mask` accepts binary input. It filters face-connected foreground
  components by minimum voxel count and optionally keeps just the largest,
  resolving ties by earliest x-fastest index. Optional closing follows
  filtering and uses dilation then erosion with a physical ball on an
  orthogonal grid. Ignore neighbours beyond the image for both passes.
  Radius must be positive and finite with a floored extent at most 16
  voxels on each axis.

## Coordinate inspection

- `coords` reads only the header of a 3D volume or 4D series. The reported
  `shape` covers the three spatial axes. Use `--voxel I J K` or
  `--world-mm X Y Z` to include both positions. Integer indices refer to
  voxel centres. Fractional and out-of-bounds positions are allowed.
  No interpolation, clipping, rounding or intensity lookup occurs.
- Use the same transform as spatial sampling. Follow the
  [NIfTI coordinate conventions](https://nifti.nimh.nih.gov/nifti-1/documentation/nifti1fields/nifti1fields_pages/qsform.html/document_view.html)
  with positive world axes pointing right, anterior and superior. Report the
  world position of voxel zero and lengths of the three transformed basis
  vectors in millimetres. These lengths can differ from header spacing.
- In JSON, `directions` contains the three unit vectors in voxel-axis order.
  Each `obliquity_deg` value is the angle to the nearest cardinal direction.
  The orientation label uses each vector's dominant signed component
  (R/L, A/P, S/I). If absolute components tie within 1e-6 for the maximum
  or two axes share a dominant world axis, return a null label and retain
  the vectors. If the mapping is unusable, inspection reports unknown
  orientation and a reason. A requested conversion fails with status 1.
- `max_corner_difference_mm` is the greatest Euclidean distance between
  corresponding sform and qform positions at the eight corner voxel centres.
  It is null when only one mapping is usable. A difference may be intentional
  when the transforms refer to different spaces.
- `fake --landmark` uses a seeded phantom with intensity 200 at
  `[width/2, height/4, depth/2]` using integer division. The origin is
  `[width/2, height/2, depth/2]`. Each index step moves 1.5 mm anterior,
  2 mm left or 3 mm superior, respectively. Use height ≥ 2 to place the
  marker to the right of the origin. This option excludes `--frames` and
  `--biased`.
- `fake --moving` requires `--frames`. A sphere of intensity 200 moves
  from x = floor(width / 4) to its reflection and back across the fixed
  seeded phantom. Its y and z indices stay centred. The radius is one
  tenth of the smallest dimension, rounded down. The time step is 250 ms
  and the offset is zero. The browser demo uses shape 64 × 64 × 32,
  seed 42 and 16 frames.

## Box regions

- `roi` accepts a scalar 3D or 4D image. Each of `--from` and `--to` takes
  three zero-based voxel indices in source order. Include both corners,
  normalize bounds independently per axis and reject out-of-grid indices.
- Report the spatial voxel count and multiply it by the absolute determinant
  of the active affine's linear part in millimetres to obtain volume in mm³.
  Require known units and a valid spatial transform. With `--mask-output`,
  create a new 3D binary mask on the source grid. Refuse to overwrite files.
- Compute one spatial mean per frame from scaled samples in source order.
  Sum in float64 and round each mean once to float32. Reject nonfinite
  data and incomplete frames. For 3D input return a single mean.
- JSON fields `from` and `to` hold normalized bounds. Report `count`,
  `volume_mm3` and the full `signal` array. Compute `mean`, population
  `std_dev` and `tsnr` over that array. Return JSON null for `tsnr`
  when the temporal variance is zero.

## PNG snapshots

`mri snapshot INPUT OUTPUT.png` accepts a scalar 3D volume or a 4D
series with one zero-based `--frame`. Frame extraction skips preceding
frames and leaves the rest of the series unchecked. The default view
is the middle axial slice. The output is an 8-bit PNG with no NIfTI
header, filename or text metadata. Pixels can still identify individuals.
Write to a temporary file and refuse to replace an existing output.

| Plane | Screen right | Screen top | Slice axis |
| --- | --- | --- | --- |
| axial | right | anterior | superior/inferior |
| coronal | right | superior | anterior/posterior |
| sagittal | anterior | superior | right/left |
| i | increasing j | decreasing k | i |
| j | increasing i | decreasing k | j |
| k | increasing i | decreasing j | k |

- Anatomical planes follow the selected transform, including permutations
  and reflections. Require every axis to be within 0.01° of a cardinal
  direction. Native planes follow storage order and support oblique or
  unoriented images. All views use the same spacing and shear checks as
  smoothing. Use the smaller in-plane spacing as the pixel pitch, round
  each scaled extent to the nearest pixel and sample voxel centres by
  nearest neighbour. Limit each side to 16,384 pixels and the uncompressed
  output raster to 64 MiB.
- `--slice INDEX` selects a zero-based source index. The default is
  floor(depth / 2). Alternatively, `--grid COLUMNS ROWS` requests N tiles
  where 1 ≤ N ≤ depth. Tile t uses floor((t + 0.5) × depth / N). Fill
  rows left to right in increasing source index order, including when
  the slice axis runs opposite to the positive world axis.
- `--window LOW HIGH` maps finite increasing limits to black and white.
  Clip values outside the range and round to the nearest grayscale byte.
  The default uses the entire selected volume's minimum and maximum for
  all tiles. Constant volumes default to black. Reject nonfinite samples.
- `--mask FILE` uses a 3D binary mask with exactly matching shape and
  geometry. Produce RGB with 50% orange (255, 128, 0) blended over
  foreground pixels, rounding halves up. Leave other pixels grayscale.
  Resample labels explicitly with nearest neighbours when needed.

## Terminal preview

`mri preview INPUT` uses the PNG snapshot rules for frames, windows,
planes, slice selection, grid layout, spacing, masks and input limits.
Write only printable ASCII and LF to stdout, including trailing spaces
to maintain equal row widths. Do not change the terminal mode or send
escape sequences. A pipe closed by the reader ends the preview normally.

- When stdout is a terminal, reserve one column and one row for wrapping
  and the prompt. Use 79 × 23 if size detection fails. Redirected output
  defaults to 80 × 40 regardless of the controlling terminal. Override
  the bounds independently with `--width` (1–512) and `--height` (1–256).
- Fit each tile using the physical aspect of the rendered image and
  characters twice as tall as wide. Round to whole cells. Reject bounds
  too small to give each tile at least one cell in each direction.
  No cell may mix slices.
- Average displayed grayscale values weighted by pixel area inside the
  character cell. Map to the nearest level of ` .:-=+*#%@` from dark to
  bright. Use `X` wherever any masked pixel covers positive area. Small
  features may disappear and mask coverage may look larger in text.

## Linked documentation viewer

- The website displays the 128 × 128 × 41 seed-42 phantom. It accepts
  no file uploads. The fixture has an identity sform and unit spacing in
  millimetres, so the zero-based indices also give the RAS coordinates.
  This shortcut applies only to the bundled fixture.
- Run `cargo run --locked -p mri-render --example preview` to regenerate
  `phantom.bin`. Each voxel takes four bytes in x-fastest order. The
  first byte holds the grayscale display value for a 0–100 window. The
  second holds 0 or 255 from normalization followed by a 0.5 threshold.
  The final two hold the original intensity rounded to hundredths as a
  little-endian unsigned integer. The viewer rejects other buffer lengths.
- Use the anatomical screen directions in the PNG specification. The
  three panels share one voxel, zoom level and mask setting. The readout
  retains the original intensity in mask mode. The CLI examples follow
  the selected slices and display layer. Zoom and crosshairs affect only
  the browser presentation.
- Click, tap or drag to select a point. Arrow keys move in the focused
  plane, Page Up and Page Down change slices, and Enter centres that
  plane. Sliders support Home and End. Keep coordinates in bounds at
  every zoom level. Reset returns to voxel (64, 64, 20), 1× and grayscale.

## Local browser preview

- The site downloads the Rust WebAssembly module before enabling the
  file chooser. After selection, clear the chooser and pass bytes alone to
  a disposable worker. The module has in-memory standard input and output,
  an empty environment and no network or filesystem access. Never send
  the filename, voxels or selected coordinates to a server, persistent
  browser storage, URL, logs or CLI examples. Local preview is for research
  and has no clinical validation.
- Accept one scalar 3D or 4D NIfTI-1 file, optionally gzip compressed, up to
  64 MiB, 8,388,608 samples across all frames and 1,024 voxels per
  spatial axis. `mri_nifti::read_image_stream`
  checks the sample limit before decoding and reads through the gzip
  checksum. The module has a 256 MiB linear memory limit. Nonfinite
  intensities are rejected. The browser receives grayscale and binary mask
  bytes plus the scaled float32 intensity for each voxel. Normalize over
  the full volume or series and threshold at 0.5, as in the quick start.
- All planes share a zero-based frame index. Keep the selected spatial voxel,
  window, binary mask threshold and zoom fixed across frames. Start paused.
  Play loops from the last frame to the first. Pause on manual frame
  selection or when the tab becomes hidden. Reset stops at frame zero.
  A single-frame series has no playback controls.
- Start a box at the crosshair and outline the selection on intersecting
  slices. Measure fixes the opposite corner and shows the count, volume and
  current frame's regional mean. Use the regional means for the plot until
  the selection is cleared. Window and mask changes leave the means unchanged.
- By default, for multi-frame series, plot the selected voxel's scaled intensity against
  zero-based frame number. The marker follows playback. Pointer or touch
  selection, arrow keys, Page Up and Page Down (ten frames), Home and End
  pause playback and seek. Max and Min jump to the first frame at each
  extreme. A constant signal has a centred horizontal line and no jump
  buttons. Its temporal signal-to-noise ratio is undefined.
- Rust computes the signal mean, population standard deviation and signed
  tSNR from all frames using the same function as `series-info --voxel`.
  Contrast and masking do not affect these values. For a display width of
  W columns (at most 1,024), keep up to 2W + 2 vertices. Preserve both
  endpoints and the minimum and maximum in each contiguous interior block
  in time order. The marker and voxel readout use the original sample even
  when a frame is omitted from the line.
- Convert finite NIfTI seconds, milliseconds or microseconds to seconds
  in Rust. With a positive interval and finite offset, show the offset plus
  the frame index times the interval. Schedule playback using the nearest
  millisecond for intervals from 1/30 s through 60 s. Use a labelled 2 fps
  preview outside that range or for invalid or unavailable intervals.
  Unknown and frequency units provide no timestamps. Playback is subject
  to browser scheduling and rendering time.
- Use snapshot spacing and orientation rules. Reject sheared grids, unknown
  units and missing or invalid transforms. For tilt over 0.01° on any axis,
  show native K (i across, j down), J (i across, k down) and I (j across,
  k down) slices with increasing indices. Preserve the sampled grid.
  For smaller tilts retain anatomical labels and signs. Rust applies all
  terms of the active affine to the selected voxel centre in both modes.
  Display RAS coordinates in millimetres to three decimal places at most.
- Local grayscale uses the snapshot window. Auto maps the finite full
  range to black through white, with constant images shown in black.
  Apply accepts two finite float32 levels with Black below White. Rust
  recomputes grayscale from the scaled intensities in a disposable worker.
  Keep the voxel readout and original mask independent of the window.
  Viewer reset restores Auto and cancels pending contrast work.
- Closing a file or leaving the page drops the local selection and returns
  to the synthetic phantom. Closing releases the viewer's references to
  the data. Browser memory reclamation is outside the viewer's control.

## Spatial sampling

Choose the sform for a positive code, otherwise a positive-code qform,
following the [NIfTI spatial conventions](https://nipy.org/nibabel/nifti_images.html).
Reject unknown units, absent transforms, singular axes and nonfinite
coordinates. Use each image's own units to convert to millimetres. Apply
the reference affine to destination voxel centres and the inverse source
affine to the resulting world positions. `resample` requires previously
aligned images. It cannot establish registration. Nearest interpolation
rounds halfway upward, allowing 16 × f64 epsilon × max(1, index) for
affine roundoff. Linear interpolation weights eight corners. Outside
the source centre bounds, use zero, allowing 1e-7 voxel tolerance for
roundoff. Copy the complete reference geometry to the output.

## Streaming series and temporal maps

- Header inspection, frame extraction and frame visitors allow up to
  2,147,483,648 samples across at most 32,767 frames. This bounds the work
  for compressed data. Even at that limit each spatial frame must fit
  134,217,728 samples. Check dimensions before multiplying or allocating.
  Whole-series operations, including MP-PCA, keep the original aggregate
  limit of 134,217,728. The browser retains its smaller limit.
- `visit_frames` accepts 3D and 4D input. `visit_series` requires 4D.
  Decode scaled frames in order and check the payload end and gzip
  trailer. Reject trailing bytes or additional gzip members. For
  `series-info`, `roi` and `temporal`, reject nonfinite samples anywhere
  and withhold all output until the visit succeeds. Retain only the
  requested time course or the running map in addition to frame decoding.
- `mri temporal INPUT OUTPUT --stat mean|std-dev|min|max` reduces frames
  at each voxel index without motion correction or resampling. Each frame
  has equal weight, independent of timing. Default to the mean. Update
  the running mean and optional sum of squared deviations in float64
  using Welford's method. Divide by the frame count for population
  variance before taking the square root. One frame yields zero standard
  deviation. Write a new 3D float32 volume preserving spatial geometry.
  Each spatial voxel needs 4 bytes of retained state for extrema, 8 for
  the mean or 16 for the standard deviation, independent of frame count.

## Diffusion series

- `Series` holds complete x-fastest frames in sequence. The aggregate
  sample limit is 134,217,728 including the fourth dimension. Preserve
  pixdim[4], toffset, and the temporal unit bits on 4D output. `frame`
  uses zero-based indices and seeks directly in regular uncompressed files.
  For gzip it streams past prior frames. It reads the selected frame
  without validating the remaining payload or gzip trailer. Use
  `visit_series` to check the entire payload. 3D commands reject 4D input.
- `series-info --voxel X Y Z` reports samples, population mean, standard
  deviation and their ratio (tSNR). A zero standard deviation yields
  undefined tSNR. Unknown timing units stay unknown. `fake --frames N`
  increments the original seed for each frame with wrapping addition
  unless `--moving` selects a fixed background.
- Optional `--bvals` and `--bvecs` go together. Require one nonnegative
  finite b-value and three finite vector components per frame, arranged
  in one and three rows respectively. Cap each sidecar at 4 MiB. Require
  a vector norm within 0.001 of one, allowing a zero vector at b ≤ 50
  s/mm². This is a structural check, with no rotation or copying of
  sidecars. The caller must establish that the gradients are correctly
  oriented and correspond to the input acquisition.
- `denoise` uses experimental real-valued local MP-PCA. The method is
  informed by [Veraart et al.](https://pmc.ncbi.nlm.nih.gov/articles/PMC5159209/)
  and [MRtrix's Exp1 estimator](https://mrtrix.readthedocs.io/en/dev/dwi_preprocessing/denoising.html).
  Require 4–256 frames, a fitting odd patch width 3–11 (default 5),
  and more voxels per patch than frames. Advance by half the patch width
  rounded down, anchoring the final tile at the far edge. Subtract each
  frame's patch mean, form the temporal sample covariance, and find the
  largest group of k smallest eigenvalues whose spread is at most
  4 × mean(group) × sqrt(k / (patch voxel count − 1)). Project onto the
  remaining eigenvectors and restore the means. Average overlapping
  estimates equally. The square root of the noise-group mean, averaged
  over patches, forms the 3D `--noise-only` output. This is a local
  implementation with its own tiling and centring conventions. Use
  before any smoothing or interpolation. No magnitude bias correction
  or motion correction is performed.
