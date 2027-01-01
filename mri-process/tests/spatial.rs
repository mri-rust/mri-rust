use mri_core::Geometry;
use mri_process::{
    ProcessError, SpatialForm, spatial_info, voxel_affine_mm, voxel_to_world, world_to_voxel,
};

#[test]
fn flipped_and_permuted_micrometres_have_known_physical_coordinates() {
    let g = Geometry {
        units: 3,
        affine: [
            [0., -2000., 0., 10000.],
            [1500., 0., 0., -6000.],
            [0., 0., -3000., 9000.],
        ],
        ..Default::default()
    };
    let info = spatial_info(&g, [5, 6, 7]).unwrap();
    assert_eq!(info.source, SpatialForm::Sform);
    assert_eq!(info.orientation().as_deref(), Some("ALI"));
    assert_eq!(info.spacing_mm, [1.5, 2., 3.]);
    assert_eq!(info.origin_mm, [10., -6., 9.]);
    assert_eq!(info.obliquity_deg, [0.; 3]);
    assert_eq!(info.max_corner_difference_mm, None);
    assert_eq!(
        voxel_affine_mm(&g).unwrap(),
        [[0., -2., 0., 10.], [1.5, 0., 0., -6.], [0., 0., -3., 9.]]
    );
    assert_eq!(voxel_to_world(&g, [1., 3., 5.]).unwrap(), [4., -4.5, -6.]);
    assert_eq!(world_to_voxel(&g, [6., -3., 0.]).unwrap(), [2., 2., 3.]);
}

#[test]
fn compare_every_corner_in_mm_including_mixed_extremes() {
    // The displacement x = 2i - 3j metres vanishes at both ends of the
    // main diagonal, but reaches six metres at (3,0,k) and (0,2,k).
    let mut g = Geometry {
        units: 1,
        qform_code: 1,
        ..Default::default()
    };
    g.affine[0] = [3., -3., 0., 0.];
    let info = spatial_info(&g, [4, 3, 1]).unwrap();
    assert_eq!(info.max_corner_difference_mm, Some(6000.));
    assert_eq!(info.orientation(), None);
    g.affine = Geometry::default().affine;
    assert_eq!(
        spatial_info(&g, [4, 3, 1])
            .unwrap()
            .max_corner_difference_mm,
        Some(0.)
    );
    g.offset = [3., 4., 0.];
    assert_eq!(
        spatial_info(&g, [4, 3, 1])
            .unwrap()
            .max_corner_difference_mm,
        Some(5000.)
    );
    g.quaternion[2] = f32::NAN;
    assert_eq!(
        spatial_info(&g, [4, 3, 1])
            .unwrap()
            .max_corner_difference_mm,
        None
    );
}

#[test]
fn directions_distinguish_oblique_ambiguous_and_invalid_transforms() {
    let mut g = Geometry {
        sform_code: 0,
        qform_code: 1,
        qfac: -1.,
        quaternion: [0., 0., (15_f32.to_radians()).sin()],
        ..Default::default()
    };
    let info = spatial_info(&g, [1; 3]).unwrap();
    assert_eq!(info.source, SpatialForm::Qform);
    let affine = voxel_affine_mm(&g).unwrap();
    let point = affine.map(|[i, j, k, origin]| i * 4. + j * 2. + k * 3. + origin);
    assert_eq!(point, voxel_to_world(&g, [4., 2., 3.]).unwrap());
    assert_eq!(info.orientation().as_deref(), Some("RAI"));
    for (value, expected) in info.obliquity_deg.into_iter().zip([30., 30., 0.]) {
        assert!((value - expected).abs() < 1e-5);
    }
    assert!((info.directions[0][1] - 0.5).abs() < 1e-6);
    g.sform_code = 2;
    g.affine = [[1., -1., 0., 0.], [1., 1., 0., 0.], [0., 0., 1., 0.]];
    let diagonal = spatial_info(&g, [2; 3]).unwrap();
    assert_eq!(diagonal.orientation(), None);
    assert!((diagonal.obliquity_deg[0] - 45.).abs() < 1e-6);
    g.affine[1] = g.affine[0];
    assert_eq!(spatial_info(&g, [2; 3]), Err(ProcessError::Transform));
    assert_eq!(voxel_to_world(&g, [0.; 3]), Err(ProcessError::Transform));
    assert_eq!(voxel_affine_mm(&g), Err(ProcessError::Transform));
    g.sform_code = 0;
    g.units = 0;
    assert_eq!(spatial_info(&g, [2; 3]), Err(ProcessError::Units));
}
