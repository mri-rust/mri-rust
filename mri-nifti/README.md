# mri-nifti

Read and write single-file NIfTI-1 MRI volumes.

Use `mri_nifti::read(path)` and `mri_nifti::write(new_path, &volume)`.
The .nii.gz suffix enables gzip. These functions handle 3D scalar NIfTI-1 images. Outputs preserve spatial calibration and use scaled float32
intensities. Descriptions and extensions are discarded. This does not anonymize an image.

Use `read_series` and `write_series` for scalar 4D images. Timing, frame
order and spatial geometry survive a rewrite. `read_frame(path, index)`
extracts a zero-based frame without allocating voxel buffers for the other
frames. Use a full series read to check the entire payload and gzip trailer.
