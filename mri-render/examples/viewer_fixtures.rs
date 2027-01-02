//! Generate synthetic browser fixtures in an empty directory.
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let directory = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("supply an output directory")?,
    );
    std::fs::create_dir_all(&directory)?;
    let mut image = mri_fake::landmark_phantom([8, 8, 6], 0)?;
    for name in ["marker.nii", "marker.nii.gz"] {
        mri_nifti::write(directory.join(name), &image)?;
    }
    image.geometry.spacing = [5., 5., 2.];
    image.geometry.affine = [[3., -4., 0., 10.], [4., 3., 0., -2.], [0., 0., 2., 7.]];
    mri_nifti::write(directory.join("tilted.nii"), &image)?;
    image.geometry.affine[0][1] = -3.;
    mri_nifti::write(directory.join("sheared.nii"), &image)?;
    image.geometry.sform_code = 0;
    mri_nifti::write(directory.join("uncoded.nii"), &image)?;
    // Less than 0.01 degrees of tilt, but a 0.003 mm shift at the centre.
    image.geometry.sform_code = 1;
    image.geometry.affine = [
        [5., -0.00075, 0., 0.],
        [0.00075, 5., 0., 0.],
        [0., 0., 2., 0.],
    ];
    image.voxels_mut().fill(-10.);
    mri_nifti::write(directory.join("constant.nii"), &image)?;
    let mut series = mri_core::Series::new(
        [8, 8, 6, 3],
        [0., 50., 100.]
            .into_iter()
            .flat_map(|level| std::iter::repeat_n(level, 8 * 8 * 6))
            .collect(),
    )?;
    series.geometry = mri_fake::landmark_phantom([8, 8, 6], 0)?.geometry;
    mri_nifti::write_series(directory.join("untimed.nii"), &series)?;
    series.timing = mri_core::Timing {
        step: 250.,
        offset: -125.,
        units: 16,
    };
    mri_nifti::write_series(directory.join("timed.nii.gz"), &series)?;
    Ok(())
}
