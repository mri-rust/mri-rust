# MRI volume and CLI behavior

- The in-memory model is a single 3D grid with float32 intensities. Each
  dimension is in 1–32767, with a total limit of 134,217,728 voxels.
  Values are stored at `x + width * (y + height * z)`. Indexing starts at zero.
- The reader accepts single-file [NIfTI-1](https://afni.nimh.nih.gov/pub/dist/doc/nifti/nifti1_h.pdf)
  with three dimensions, signed or unsigned 8/16/32/64-bit integer or 32/64-bit
  floating-point samples, and either byte order. The voxel offset must be an
  integer from 352 through 16 MiB. The input stream must end after the voxel array.
  The filename must end in `.nii` or `.nii.gz`. The latter selects gzip.
- The reader uses the nifti crate to convert scaled intensities to float32.
  Float64 and large integers can lose precision. The writer uses float32,
  unit slope, and zero intercept. Spacing, spatial units, qform and sform
  fields are carried through. No resampling or reorientation is performed.
  Output uses a temporary file in the destination directory and refuses
  existing paths. Conversion drops extensions and nonspatial metadata.
- `stats` returns the minimum, maximum, and arithmetic mean over all voxels.
  `normalize` maps the minimum to zero and the maximum to one. Constant
  images become zero. `threshold` returns a float32 mask with one at or
  above the cutoff and zero below. These operations reject nonfinite inputs
  before mutating an image. Geometry remains unchanged.
- `fake` builds a synthetic pattern from nested ellipsoids, cavities, and
  deterministic uniform noise. The default shape is 128 × 128 × 64 with
  1 mm spacing, seed zero and output `phantom.nii.gz`. No external data
  or random device is needed to generate the values.
- CLI status codes are 0 for success or help, 1 for execution failures,
  and 2 for argument errors. `info` prints dimensions, spacing, minimum,
  maximum, and mean to standard output. File-writing commands are quiet
  on success unless the caller requests a report. Errors go to standard error.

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
