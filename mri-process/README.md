# mri-process

Intensity statistics, normalization and masking for MRI volumes.

`stats(&volume)` returns minimum, maximum and mean. `normalize(&mut volume)`
maps intensities to [0, 1], with zero for constant input.
`threshold(&mut volume, cutoff)` writes one for values at or above the
cutoff and zero elsewhere. Both transformations preserve geometry and
reject nonfinite values before making changes.
