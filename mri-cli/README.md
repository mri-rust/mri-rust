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
