# mri-fake

Reproducible synthetic MRI phantoms.

`mri_fake::phantom([128, 128, 41], 42)` creates a deterministic volume with
geometric regions, paired cavities, and noise. It uses no patient data.
The corresponding command is `mri fake --shape 128,128,41 --seed 42`.
Run `mri fake --help` to see output and size options.
