use mri_core::Volume;
use mri_render::{IntensityWindow, Plane, Slices, Snapshot};

#[test]
fn window_rounds_midpoints_and_clips_extremes() {
    let window = IntensityWindow::new(0., 400.).unwrap();
    assert_eq!(
        [f32::MIN, 200., f32::MAX].map(|v| window.gray(v)),
        [0, 128, 255]
    );
    let extremes = IntensityWindow::new(f32::MIN, f32::MAX).unwrap();
    assert_eq!(extremes.gray(0.), 128);
    for [a, b] in [[2., 1.], [1., 1.], [f32::NAN, 0.], [0., f32::INFINITY]] {
        assert!(IntensityWindow::new(a, b).is_err());
    }
}

#[test]
fn axial_display_flips_rows_and_native_planes_follow_storage() {
    let image = Volume::new([2, 3, 2], (0..12).map(|n| n as f32).collect()).unwrap();
    for (plane, size, expected) in [
        (Plane::Axial, [2, 3], vec![10, 11, 8, 9, 6, 7]),
        (Plane::Coronal, [2, 2], vec![8, 9, 2, 3]),
        (Plane::Sagittal, [3, 2], vec![7, 9, 11, 1, 3, 5]),
        (Plane::I, [3, 2], vec![1, 3, 5, 7, 9, 11]),
        (Plane::J, [2, 2], vec![2, 3, 8, 9]),
        (Plane::K, [2, 3], vec![6, 7, 8, 9, 10, 11]),
    ] {
        let raster = Snapshot {
            plane,
            window: Some([0., 255.]),
            ..Default::default()
        }
        .render(&image, None)
        .unwrap();
        assert_eq!(raster.size(), size);
        assert_eq!(raster.channels(), 1);
        assert_eq!(raster.pixels(), expected, "{plane:?}");
    }
}

#[test]
fn montage_uses_a_shared_window_and_row_major_tiles() {
    let volume = Volume::new([2, 1, 10], (0..20).map(|n| n as f32).collect()).unwrap();
    let options = Snapshot {
        slices: Slices::Grid {
            columns: 2,
            rows: 2,
        },
        ..Default::default()
    };
    let raster = options.render(&volume, None).unwrap();
    assert_eq!(raster.size(), [4, 2]);
    assert_eq!(raster.slice_indices(), [1, 3, 6, 8]);
    assert_eq!(raster.pixels(), [27, 40, 81, 94, 161, 174, 215, 228]);
    let constant = Volume::new([2, 1, 4], vec![2.; 8]).unwrap();
    assert_eq!(options.render(&constant, None).unwrap().pixels(), [0; 8]);
    let signed = Volume::new([5, 1, 1], vec![-3., -1., 0., 1., 3.]).unwrap();
    let limits = Snapshot {
        window: Some([-1., 1.]),
        ..Default::default()
    };
    assert_eq!(
        limits.render(&signed, None).unwrap().pixels(),
        [0, 0, 128, 255, 255]
    );
}

#[test]
fn oblique_and_unknown_orientations_require_native_axes() {
    let mut v = Volume::new([2, 2, 1], vec![0., 1., 2., 3.]).unwrap();
    let native = Snapshot {
        plane: Plane::K,
        ..Default::default()
    };
    let axial = Snapshot::default();
    v.geometry.affine = [[3., -4., 0., 0.], [4., 3., 0., 0.], [0., 0., 1., 0.]];
    assert!(axial.render(&v, None).is_err());
    assert_eq!(native.render(&v, None).unwrap().size(), [2, 2]);
    v.geometry.affine[0][1] += 1.;
    assert!(native.render(&v, None).is_err());
    v.geometry.sform_code = 0;
    v.geometry.spacing = [1., 3., 2.];
    assert!(axial.render(&v, None).is_err());
    assert_eq!(native.render(&v, None).unwrap().size(), [2, 6]);
    v.geometry.qform_code = 1;
    v.geometry.quaternion = [0., 0., 1.];
    assert_eq!(
        axial.render(&v, None).unwrap().pixels(),
        [85, 0, 85, 0, 85, 0, 255, 170, 255, 170, 255, 170]
    );
    v.geometry.units = 0;
    assert!(native.render(&v, None).is_err());
}

#[test]
fn bad_grids_limits_masks_and_nonfinite_values_fail() {
    let mut v = Volume::new([2, 2, 2], vec![0.; 8]).unwrap();
    for slices in [
        Slices::Index(2),
        Slices::Grid {
            columns: 0,
            rows: 1,
        },
        Slices::Grid {
            columns: 3,
            rows: 1,
        },
        Slices::Grid {
            columns: usize::MAX,
            rows: 2,
        },
    ] {
        assert!(
            Snapshot {
                slices,
                ..Default::default()
            }
            .render(&v, None)
            .is_err()
        );
    }
    for window in [[0., 0.], [1., 0.], [f32::NAN, 1.], [1., f32::INFINITY]] {
        assert!(
            Snapshot {
                window: Some(window),
                ..Default::default()
            }
            .render(&v, None)
            .is_err()
        );
    }
    let options = Snapshot::default();
    let mut wide = Volume::new([8193, 1, 1], vec![0.; 8193]).unwrap();
    wide.geometry.affine[1][1] = 8192.;
    assert!(options.render(&wide, None).is_err());
    let mut mask = v.clone();
    mask.voxels_mut()[1] = 2.;
    assert!(options.render(&v, Some(&mask)).is_err());
    mask.voxels_mut()[1] = 1.;
    mask.geometry.affine[0][3] = 1.;
    assert!(options.render(&v, Some(&mask)).is_err());
    v.geometry.affine[0][0] = f32::MAX;
    assert!(options.render(&v, None).is_err());
    v.geometry.affine[0][0] = 1.;
    v.voxels_mut()[0] = f32::NAN;
    assert!(options.render(&v, None).is_err());
}

#[test]
fn overlay_positions_follow_the_same_nearest_neighbour_grid() {
    let mut image = Volume::new([3, 1, 1], vec![0., 1., 2.]).unwrap();
    image.geometry.affine[0][0] = 2.;
    let mut mask = image.clone();
    mask.voxels_mut().copy_from_slice(&[0., 1., 0.]);
    let raster = Snapshot::default().render(&image, Some(&mask)).unwrap();
    assert_eq!(raster.size(), [6, 1]);
    assert_eq!(raster.channels(), 3);
    assert_eq!(
        raster.pixels(),
        [
            0, 0, 0, 0, 0, 0, 192, 128, 64, 192, 128, 64, 255, 255, 255, 255, 255, 255
        ]
    );
}
