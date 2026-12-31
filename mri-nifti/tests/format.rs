use mri_core::Volume;
use mri_nifti::{read, write};
use std::fs;

#[test]
fn round_trip_geometry_order_and_no_clobber() {
    let dir = tempfile::tempdir().unwrap();
    let mut v = Volume::new([2, 3, 4], (0..24).map(|n| n as f32 - 1.).collect()).unwrap();
    v.geometry.spacing = [1., 2., 3.];
    v.geometry.affine[1] = [0., -2., 0., 3.];
    v.geometry.affine[2] = [0., 0., 3., -4.];
    v.geometry.offset = [3., -2., 5.];
    v.geometry.qform_code = 1;
    v.geometry.qfac = -1.;
    v.geometry.quaternion = [0.5, 0., 0.];
    for name in ["test.1.nii", "test.1.nii.gz"] {
        let path = dir.path().join(name);
        write(&path, &v).unwrap();
        assert!(write(&path, &v).is_err());
        let loaded = read(&path).unwrap();
        assert_eq!(loaded.geometry, v.geometry);
        assert_eq!(loaded.shape(), v.shape());
        assert_eq!(loaded.voxels(), v.voxels());
        let bytes = fs::read(&path).unwrap();
        fs::write(&path, &bytes[..bytes.len() - 2]).unwrap();
        assert!(read(&path).is_err());
    }
}

// An independently assembled header tests scaling, byte order and extension offsets.
#[test]
fn big_endian_int16_with_scaling() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scaled.nii");
    let mut bytes = vec![0u8; 368];
    bytes[..4].copy_from_slice(&348i32.to_be_bytes());
    for (pos, val) in [(40, 3i16), (42, 2), (44, 1), (46, 1), (70, 4), (72, 16)] {
        bytes[pos..pos + 2].copy_from_slice(&val.to_be_bytes());
    }
    for (pos, val) in [
        (80, 1f32),
        (84, 1.),
        (88, 1.),
        (108, 368.),
        (112, 2.),
        (116, 7.),
    ] {
        bytes[pos..pos + 4].copy_from_slice(&val.to_be_bytes());
    }
    bytes[344..348].copy_from_slice(b"n+1\0");
    bytes.extend_from_slice(&[0xff, 0xfe, 0, 5]);
    fs::write(&path, &bytes).unwrap();
    let v = read(&path).unwrap();
    assert_eq!(v.voxels(), &[3., 17.]);
    let saved = dir.path().join("out.nii");
    write(&saved, &v).unwrap();
    assert_eq!(read(saved).unwrap().voxels(), v.voxels());
    for (pos, value) in [(41, 4), (43, 0), (73, 32), (344, 0)] {
        let mut invalid = bytes.clone();
        invalid[pos] = value;
        fs::write(&path, invalid).unwrap();
        assert!(read(&path).is_err());
    }
}
