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
  on success. Errors go to standard error.
