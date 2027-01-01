# mri-cli

Command-line tools for MRI volumes.

The `mri` wrapper and the standalone `mri-cli` binary both call
`mri_cli::run()`. Run `cargo run -p mri-cli -- fake --help` from the workspace.

```sh
mri fake --seed 42 -o data.nii.gz
mri info data.nii.gz
mri convert data.nii.gz data.nii
mri normalize data.nii scaled.nii
mri threshold scaled.nii mask.nii.gz --cutoff 0.5
```

Use new output filenames. Existing files are never replaced.

## Inspection on main

```sh
mri info data.nii.gz --header-only --json
mri info data.nii.gz --json
mri stats data.nii.gz --mask mask.nii.gz --json
mri overlap mask.nii.gz second.nii.gz --json
mri series-info series.nii.gz --voxel 1 2 3 --json
```

Header-only mode accepts 3D and 4D inputs. It skips intensity statistics
and cannot detect a truncated voxel payload. Each successful JSON command
prints one object to standard output. Diagnostics go to standard error.

## Coordinates on main

```sh
mri coords data.nii.gz
mri coords data.nii.gz --voxel 10 12.5 4 --json
mri coords data.nii.gz --world-mm -10 5 0
```

The command reads only the header. It reports the selected transform and
the angle of each voxel axis to the nearest cardinal direction. If both
transforms are valid it also compares their positions at the eight corner
voxel centres. Supply either a zero-based voxel position or a world point
in millimetres. Neither is rounded or clipped to the image bounds.
See the [coordinate conventions](../spec/index.md#coordinate-inspection).

## Processing on main

```sh
mri stats data.nii --mask mask.nii.gz
mri normalize data.nii clipped.nii --mask mask.nii.gz --percentiles 2 98 --report
mri normalize data.nii z.nii --mask mask.nii.gz --zscore --report
mri smooth data.nii smoothed.nii --fwhm-mm 2
mri threshold data.nii second.nii --cutoff 75
mri overlap mask.nii.gz second.nii
```

Masks must be binary and have the same grid and geometry as the image.
The normalization commands set values outside the mask to zero.

Use `clean-mask` for component filtering or closing, `resample` to match a
reference grid, and `bias-correct` for N4 in Rust. The 4D commands are `frame`, `series-info` and
experimental `denoise`. Each accepts `--help` for its precise input contract.
