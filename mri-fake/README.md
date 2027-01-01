# mri-fake

Reproducible synthetic MRI phantoms.

`mri_fake::phantom([128, 128, 41], 42)` creates a deterministic volume with
geometric regions, paired cavities, and noise. It uses no patient data.
The corresponding command is `mri fake --shape 128,128,41 --seed 42`.
Run `mri fake --help` to see output and size options.

`biased_phantom` returns a uniform ellipsoid affected by a smooth gain and
the exact field. `repeated` returns a 4D phantom with a different noise seed
in each frame. Use `mri fake --biased` or `mri fake --frames 12`.
