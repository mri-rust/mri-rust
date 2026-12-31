# mri-nifti

Read and write single-file NIfTI-1 MRI volumes.

Use `mri_nifti::read(path)` and `mri_nifti::write(new_path, &volume)`.
The .nii.gz suffix enables gzip. Input must be a single-file 3D scalar
NIfTI-1 volume. Outputs preserve spatial calibration and use scaled float32
intensities. Descriptions, extensions and other nonspatial metadata are
discarded. This does not anonymize an image.
