# mri-fake

Reproducible synthetic MRI phantoms.

`mri_fake::phantom([128, 128, 41], 42)` creates a deterministic volume with
geometric regions, paired cavities, and noise. It uses no patient data.
The corresponding command is `mri fake --shape 128,128,41 --seed 42`.
Run `mri fake --help` to see output and size options.

`relaxation_phantom(shape, contrast)` generates matching synthetic T1, T2
and relative proton-density maps with `Contrast::T1`, `Contrast::T2` and
`Contrast::ProtonDensity`. Use `Contrast::Flair(sequence)` to simulate the
corresponding noiseless FLAIR magnitude directly. The CLI equivalents are
`mri fake --map t1`, `--map t2`, `--map pd` and `mri fake --flair`.

`biased_phantom` returns a uniform ellipsoid affected by a smooth gain and
the exact field. `repeated` returns a 4D phantom with a different noise seed
in each frame. Use `mri fake --biased` or `mri fake --frames 12`.

`moving([64, 64, 32], 16, 42)` keeps the noise fixed and moves a bright
sphere along the x axis. The series records 250 ms per frame. Reproduce
the viewer demo with `mri fake --moving --frames 16 --shape 64,64,32 --seed 42`.

`landmark_phantom([8, 8, 6], 42)` places a single intensity-200 marker at
voxel `[4, 2, 3]` on a grid with 1.5, 2 and 3 mm spacing. Its world position
is `[4, 0, 0]` mm. All other intensities match the ordinary seeded phantom.

```sh
mri fake --landmark --shape 8,8,6 --seed 42 -o marker.nii.gz
mri coords marker.nii.gz --voxel 4 2 3
```
