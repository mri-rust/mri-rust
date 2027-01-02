use mri_core::Geometry;
use mri_process::{ProcessError, VoxelBox, voxel_volume_mm3};

#[test]
fn inclusive_corners_and_mask_use_storage_indices() {
    let region = VoxelBox::new([3, 2, 2], [2, 0, 1], [1, 1, 1]).unwrap();
    assert_eq!(region.corners(), [[1, 0, 1], [2, 1, 1]]);
    assert_eq!(region.count(), 4);
    let samples: Vec<_> = (0..24).map(|i| i as f32).collect();
    assert_eq!(region.mean_signal(&samples).unwrap(), [9., 21.]);
    let g = Geometry {
        offset: [1., 2., 3.],
        ..Geometry::default()
    };
    let mask = region.mask(&g);
    assert_eq!(mask.geometry, g);
    assert_eq!(
        mask.voxels(),
        &[0., 0., 0., 0., 0., 0., 0., 1., 1., 0., 1., 1.]
    );
    let single = VoxelBox::new([3, 2, 2], [0; 3], [0; 3]).unwrap();
    assert_eq!(single.count(), 1);
    assert_eq!(single.mean_signal(&samples).unwrap(), [0., 12.]);
}

#[test]
fn physical_volume_uses_the_active_affine_and_cubic_units() {
    let mut g = Geometry {
        units: 3,
        qform_code: 1,
        spacing: [2000., 3000., 4000.],
        qfac: -1.,
        affine: [
            [3000., -4000., 0., -10.],
            [4000., 3000., 0., 20.],
            [0., 0., -2000., 0.],
        ],
        ..Geometry::default()
    };
    assert_eq!(voxel_volume_mm3(&g).unwrap(), 50.);
    g.affine[0][2] = 1000.;
    assert_eq!(voxel_volume_mm3(&g).unwrap(), 50.);
    g.sform_code = 0;
    assert_eq!(voxel_volume_mm3(&g).unwrap(), 24.);
    g.units = 0;
    assert_eq!(voxel_volume_mm3(&g), Err(ProcessError::Units));
    g.qform_code = 0;
    assert_eq!(voxel_volume_mm3(&g), Err(ProcessError::Transform));
}

#[test]
fn invalid_regions_and_incomplete_frames_fail() {
    for point in [[3, 0, 0], [0, 2, 0], [0, 0, usize::MAX]] {
        assert_eq!(
            VoxelBox::new([3, 2, 2], [0; 3], point),
            Err(ProcessError::RegionBounds)
        );
    }
    assert!(VoxelBox::new([0; 3], [0; 3], [0; 3]).is_err());
    let region = VoxelBox::new([2, 1, 1], [0; 3], [0; 3]).unwrap();
    assert!(region.mean_signal(&[]).is_err());
    assert!(region.mean_signal(&[0., 1., 2.]).is_err());
    assert_eq!(
        region.mean_signal(&[0., f32::NAN]),
        Err(ProcessError::NonFinite)
    );
}
