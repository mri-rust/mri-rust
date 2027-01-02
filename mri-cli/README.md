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

## FLAIR simulation on main

```sh
mri fake --flair -o direct.nii.gz
mri fake --map t1 -o t1.nii.gz
mri fake --map t2 -o t2.nii.gz
mri fake --map pd -o pd.nii.gz
mri flair synthesize rebuilt.nii.gz --t1 t1.nii.gz --t2 t2.nii.gz --pd pd.nii.gz --report
mri flair signal --t1-ms 4000 --t2-ms 2000 --ti-ms 1000
mri flair sweep --t1-ms 4000 --t2-ms 2000 --inversion-factor 0.8 \
  --range-ms 500 4000 --samples 71 > curve.json
```

The two synthetic images have identical voxel values. Timing options
`--tr-ms`, `--te-ms` and either `--ti-ms` or `--null-t1-ms` work with
`fake --flair`, `flair synthesize` and `flair signal`. Supply quantitative
T1 and T2 maps in milliseconds. See [FLAIR simulation](../spec/index.md#flair-simulation).

All FLAIR commands accept `--inversion-factor` between 0 (excluded) and
1 (perfect inversion, the default). For `sweep`, supply a range of
inversion times. The JSON includes signed signal and magnitude at each
sample, plus the analytic tissue null even when it falls outside the range.

## Phantom comparisons on main

Use a headerless table of inversion time in milliseconds and magnitude
separated by whitespace. Use `--table -` to read standard input.

```sh
mri flair compare --table flair.tsv --t1-ms 4000 --t2-ms 2000 \
  --inversion-factor 0.8 --hold-out-ms 1500,2000,3000
```

To predict every measurement once, run

```sh
mri flair compare --table flair.tsv --t1-ms 4000 --t2-ms 2000 \
  --inversion-factor 0.8 --leave-one-ti-out
```

Each entry in `folds` reports the excluded TI, the scale fitted on the
other delays and the errors at that TI. The top-level `held_out` errors
give equal weight to each reading. Both evaluation modes work with images.

For NIfTI inputs, supply one explicit delay per frame in file order and a
3D binary mask selecting one homogeneous compartment. This example
creates a fluid mask from the synthetic T1 map and compares three
simulated images on that grid.

```sh
mri fake --map t1 --shape 64,64,17 -o phantom-t1.nii
mri threshold phantom-t1.nii fluid.nii --cutoff 3999
mri fake --flair --shape 64,64,17 --ti-ms 500 -o a.nii
mri fake --flair --shape 64,64,17 --ti-ms 2000 -o b.nii
mri fake --flair --shape 64,64,17 --ti-ms 3500 -o c.nii
mri flair compare a.nii b.nii c.nii --mask fluid.nii \
  --ti-ms 500,2000,3500 --hold-out-ms 2000 \
  --t1-ms 4000 --t2-ms 2000 --tr-ms 9000 --te-ms 100
```

The mask contains 4,304 voxels. The fitted scale is approximately one
because the same model generated the data. All observations must share
one intensity scale. Each repeat of a reserved
delay stays out of calibration. The JSON report separates calibration
and held-out errors and lists residuals in input order.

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

## Batch checks on main

```sh
mri batch *.nii.gz --header-only
mri batch data.nii.gz data.nii --world-mm 64 64 32 --sheet checks.png > checks.jsonl
```

Each input gets a JSON line with a zero-based index, including failures.
The default checks all frames. Add `--include-filenames` only if basenames
are safe to disclose. Use a common world point only on aligned scans.
See [batch quality checks](../spec/index.md#batch-quality-checks).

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

## Terminal preview on main

```sh
mri preview data.nii --plane sagittal --slice 12
mri preview series.nii.gz --frame 0 --plane k --width 40 --height 16
mri preview data.nii --grid 2 2 --window 0 100 --mask mask.nii.gz > slices.txt
```

The plain ASCII preview fits the terminal. Redirected output uses a maximum
of 80 columns and 40 rows. Override either bound with `--width` (1–512)
or `--height` (1–256). Bright pixels use dense characters. An `X` means
the character overlaps the mask, even if only partly. No header or path
is included. The image itself may still contain identifying details.

## PNG snapshots on main

```sh
mri snapshot data.nii slice.png --plane sagittal --slice 12
mri snapshot data.nii overlay.png --mask mask.nii.gz --grid 4 2 --window 0 100
mri snapshot series.nii.gz first.png --frame 0 --plane k
```

The default is the middle axial slice. Use `--plane i`, `j` or `k` for
native slices of oblique images. A binary mask must match the source
geometry and shape. If the images are already aligned in world space,
use `mri resample mask.nii aligned.nii --reference data.nii --method nearest`
to sample a mask on the image grid. See the [display conventions](../spec/index.md#png-snapshots).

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
reference grid, and `bias-correct` for N4 in Rust. The 4D commands include
`frame`, `series-info`, `temporal` and experimental `denoise`.

## Streaming 4D measurements on main

```sh
mri temporal series.nii.gz mean.nii.gz
mri temporal series.nii.gz sd.nii.gz --stat std-dev
mri temporal series.nii.gz peak.nii.gz --stat max
mri temporal series.nii.gz minimum.nii.gz --stat min
```

Each output is a new 3D float32 image on the input grid. All frames have
equal weight. Use aligned frames when you need voxel correspondence.
`temporal`, `series-info` and `roi` process one frame at a time and check
the complete payload before writing results. See the [streaming limits](../spec/index.md#streaming-series-and-temporal-maps).

Use `mri fake --moving --frames 16 --shape 64,64,32 --seed 42 -o moving.nii.gz`
to create the 4D viewer demo. Inspect its moving marker with
`mri series-info moving.nii.gz --voxel 47 32 16`.

Run `mri roi moving.nii.gz --from 32 32 16 --to 30 30 14 --json` to measure
a box on a 3D or 4D image with a valid transform and known spatial units.
Both zero-based corners are included. The report gives the voxel count,
volume in mm³, one spatial mean per frame and temporal statistics of those
means. Add `--mask-output box.nii.gz` to save a new 3D mask on the input grid.
