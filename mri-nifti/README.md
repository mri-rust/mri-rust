# mri-nifti

Read and write single-file NIfTI-1 MRI volumes.

Use `mri_nifti::read(path)` and `mri_nifti::write(new_path, &volume)`.
The .nii.gz suffix enables gzip. These functions handle 3D scalar NIfTI-1 images. Outputs preserve spatial calibration and use scaled float32
intensities. Descriptions and extensions are discarded. This does not anonymize an image.

Use `read_series` and `write_series` for scalar 4D images. Timing, frame
order and spatial geometry survive a rewrite. `read_frame(path, index)`
extracts a zero-based frame without allocating voxel buffers for the other
frames. Use a full series read to check the entire payload and gzip trailer.

Use `read_header(path)` to inspect the shape, original scalar datatype,
geometry and optional timing of a 3D or 4D input. This checks the 348-byte
header only. It does not read extensions or validate the voxel payload.
Use `read_with_header(path)` to get both the original header metadata and
the scaled 3D volume in a single pass.

Use `read_stream(source, max_voxels)` with any Rust reader for a complete
3D volume. It detects gzip from the first two bytes, checks the sample
limit before decoding voxels and rejects truncated or trailing data.
The caller can apply a separate byte limit to the input.

`read_image_stream(source, max_samples)` accepts a complete 3D or 4D image.
It returns a `Header` and a buffer of scaled float32 samples in x-fastest,
frame-last order. The limit applies to the combined sample count across
all frames. The same gzip and trailing-data checks apply.
