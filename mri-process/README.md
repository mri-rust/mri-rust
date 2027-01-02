# mri-process

Intensity statistics, normalization and masking for MRI volumes.

`stats(&volume)` returns minimum, maximum and mean. `normalize(&mut volume)`
maps intensities to [0, 1], with zero for constant input.
`threshold(&mut volume, cutoff)` writes one for values at or above the
cutoff and zero elsewhere. Both transformations preserve geometry and
reject nonfinite values before making changes.

`signal_stats(&samples)` accepts a time course from `Series::signal`. It
reports the first frame at each extreme, the minimum, maximum, mean,
population standard deviation and temporal signal-to-noise ratio (tSNR).
The ratio is signed and is `None` for a constant signal.

## Region and mask processing

```rust
use mri_core::Volume;
use mri_process::{Normalization, normalize_with, region_stats};

let mut image = Volume::new([3, 1, 1], vec![0., 10., 20.]).unwrap();
let mask = Volume::new([3, 1, 1], vec![0., 1., 1.]).unwrap();
let summary = region_stats(&image, Some(&mask)).unwrap();
assert_eq!(summary.mean, 15.);
normalize_with(&mut image, Some(&mask), Normalization::ZScore).unwrap();
assert_eq!(image.voxels(), &[0., -1., 1.]);
```

Use `Normalization::Percentiles { low: 2., high: 98. }` for clipped scaling.
The returned `Fit` records the input intensity bounds or mean and population
standard deviation. Masks must be binary with identical shape and geometry.
`overlap` reports Dice and Jaccard with the associated foreground counts.
`smooth(&mut image, 2.)` applies a 2 mm FWHM Gaussian to continuous data
on an orthogonal grid with known spatial units.

## Advanced operations on main

- `TemporalMap::new(TemporalStatistic::StdDev, &first)` starts a map of
  population standard deviations across frames. Call `push(&frame)` on
  each subsequent aligned volume, then `finish()` for the 3D result.
  `Mean`, `Min` and `Max` are also available. The accumulator rejects grid
  mismatches and nonfinite samples without changing the running result.
- `RunningStats::default()` accumulates values with `push` and returns
  population statistics with `summary`. Use `WorldLookup::new(&image)`
  for repeated nearest voxel queries in RAS millimetres.
- `VoxelBox::new(shape, a, b)` selects two inclusive zero-based voxel corners
  in either order. Use `frame_mean` while streaming a series or
  `mean_signal` for an in-memory sequence. Use
  `mask` for a binary volume. Multiply `count()` by `voxel_volume_mm3(&geometry)?`
  to measure the region in cubic millimetres.
- `filter_components` uses six-connected foreground. `close_mask` uses a ball in millimetres.
- `voxel_to_world` and `world_to_voxel` use millimetres. `resample` takes a reference volume and an explicit `Interpolation` method.
- `spatial_info(&volume.geometry, volume.shape())` reports the selected transform,
  origin, axis lengths, unit directions, obliquity angles and maximum corner
  distance between valid sform and qform mappings. Its `orientation()` method
  returns the three dominant axis labels when unambiguous.
- `n4_field(&image, mask.as_ref())` fits a multilevel N4 field in Rust using the [itk](https://github.com/itk-rust/itk-rust) image grid. `correct_bias` divides the input by the fitted field.
- `gradients` checks FSL diffusion tables. Experimental `denoise` takes an unfiltered series and returns a denoised series and a 3D noise map.
