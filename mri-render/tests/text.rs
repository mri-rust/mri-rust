use mri_core::Volume;
use mri_render::{Plane, Slices, Snapshot};

#[test]
fn fractional_pixel_areas_and_extreme_output_bounds() {
    let v = Volume::new([3, 1, 1], vec![0., 1., 0.]).unwrap();
    let raster = Snapshot::default().render(&v, None).unwrap();
    // Each character receives half of the white centre pixel and one
    // whole black pixel, giving 1/3 of full brightness.
    assert_eq!(raster.ascii(2, 1).unwrap(), "--\n");
    assert_eq!(raster.ascii(1, 1).unwrap(), "-\n");
    assert_eq!(raster.ascii(6, 1).unwrap(), "  @@  \n");
    for (width, height) in [(0, 1), (1, 0), (usize::MAX, 1), (1, 257)] {
        assert!(raster.ascii(width, height).is_err());
    }
}

#[test]
fn screen_orientation_and_character_aspect_match_the_image() {
    let v = Volume::new([2, 2, 1], vec![0., 1., 1., 0.]).unwrap();
    let axial = Snapshot::default().render(&v, None).unwrap();
    assert_eq!(axial.ascii(4, 9).unwrap(), "@@  \n  @@\n");
    assert_eq!(axial.ascii(99, 2).unwrap(), "@@  \n  @@\n");
    let native = Snapshot {
        plane: Plane::K,
        ..Default::default()
    };
    let raster = native.render(&v, None).unwrap();
    assert_eq!(raster.ascii(4, 2).unwrap(), "  @@\n@@  \n");
    let full = raster.ascii(512, 256).unwrap();
    assert_eq!(full.len(), 513 * 256);
    assert!(full.lines().all(|line| line.len() == 512));
}

#[test]
fn a_small_mask_survives_averaging_without_bleeding_between_tiles() {
    let v = Volume::new([3, 1, 2], vec![0., 0., 0., 1., 1., 1.]).unwrap();
    let mask = Volume::new([3, 1, 2], vec![0., 0., 1., 0., 0., 0.]).unwrap();
    let grid = Snapshot {
        slices: Slices::Grid {
            columns: 2,
            rows: 1,
        },
        ..Default::default()
    };
    let raster = grid.render(&v, Some(&mask)).unwrap();
    assert_eq!(raster.ascii(3, 1).unwrap(), "X@\n");
    assert_eq!(raster.ascii(6, 1).unwrap(), "  X@@@\n");
    assert!(raster.ascii(1, 2).is_err());
    let grid = Snapshot {
        slices: Slices::Grid {
            columns: 1,
            rows: 2,
        },
        ..grid
    };
    let raster = grid.render(&v, None).unwrap();
    assert_eq!(raster.ascii(6, 3).unwrap(), "      \n@@@@@@\n");
}
