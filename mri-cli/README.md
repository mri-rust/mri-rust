# mri-cli

Command-line tools for MRI volumes.

The `mri` wrapper and the standalone `mri-cli` binary both call
`mri_cli::run()`. Run `cargo run -p mri-cli -- fake --help` from the workspace.
Both `mri` and `mri fake` print help and exit successfully when run without
options. Run `mri fake -o phantom.nii.gz` to generate the default phantom.

```sh
mri fake --seed 42 -o data.nii.gz
mri info data.nii.gz
mri convert data.nii.gz data.nii
mri normalize data.nii scaled.nii
mri threshold scaled.nii mask.nii.gz --cutoff 0.5
```

Use new output filenames. Existing files are never replaced.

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
