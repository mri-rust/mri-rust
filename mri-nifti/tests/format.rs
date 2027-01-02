use mri_core::Volume;
use mri_nifti::{read, read_header, read_with_header, write};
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
    let (header, v) = read_with_header(&path).unwrap();
    assert_eq!(header, read_header(&path).unwrap());
    assert_eq!(header.datatype, "int16");
    assert_eq!(header.shape, [2, 1, 1]);
    assert_eq!(v.voxels(), &[3., 17.]);
    let mut frames = 0;
    let visited = mri_nifti::visit_frames(&path, |i, frame| {
        assert_eq!(i, 0);
        assert_eq!(frame.voxels(), &[3., 17.]);
        frames += 1;
        Ok(())
    })
    .unwrap();
    assert_eq!(visited, header);
    assert_eq!(frames, 1);
    let saved = dir.path().join("out.nii");
    write(&saved, &v).unwrap();
    assert_eq!(read(saved).unwrap().voxels(), v.voxels());
    for (pos, value) in [(41, 4), (43, 0), (73, 32), (344, 0), (108, 0)] {
        let mut invalid = bytes.clone();
        invalid[pos] = value;
        fs::write(&path, invalid).unwrap();
        assert!(read_header(&path).is_err());
        assert!(read(&path).is_err());
    }
}

#[test]
fn compressed_header_without_voxels_is_inspectable() {
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("sample.nii");
    let dst = dir.path().join("header.nii.gz");
    let mut series = mri_core::Series::new([2, 3, 4, 5], vec![0.; 120]).unwrap();
    series.timing.step = 1.25;
    series.timing.units = 8;
    mri_nifti::write_series(&src, &series).unwrap();
    let bytes = fs::read(src).unwrap();
    let mut gzip = GzEncoder::new(fs::File::create(&dst).unwrap(), Compression::fast());
    gzip.write_all(&bytes[..348]).unwrap();
    gzip.finish().unwrap();
    let h = read_header(&dst).unwrap();
    assert_eq!(h.shape, series.shape());
    assert_eq!(h.timing, Some(series.timing));
    assert_eq!(h.geometry, series.geometry);
    assert!(mri_nifti::read_series(&dst).is_err());
}

#[test]
fn four_dimensional_order_timing_and_frame_extraction() {
    use mri_core::{Series, Timing, series_count};
    use mri_nifti::{read_frame, read_series, write_series};
    assert!(series_count([32767, 32767, 1, 1]).is_err());
    assert!(series_count([1, 2, 3, 0]).is_err());
    let mut series = Series::new([2, 3, 4, 5], (0..120).map(|i| i as f32).collect()).unwrap();
    series.timing = Timing {
        step: 1.5,
        units: 8,
        offset: 0.25,
    };
    series.geometry.affine[2][3] = 5.;
    assert_eq!(
        series.signal([1, 2, 3]).unwrap(),
        [23., 47., 71., 95., 119.]
    );
    assert!(series.signal([2, 0, 0]).is_none());
    assert!(series.volume(usize::MAX).is_none());
    let dir = tempfile::tempdir().unwrap();
    for name in ["series.nii", "series.nii.gz"] {
        let file = dir.path().join(name);
        write_series(&file, &series).unwrap();
        assert!(read_series(&file).unwrap() == series);
        assert!(read(&file).is_err());
        assert!(read_frame(&file, 5).is_err());
        for t in [0, 1, 4] {
            assert!(read_frame(&file, t).unwrap() == series.volume(t).unwrap());
        }
        assert!(write_series(&file, &series).is_err());
        let bytes = fs::read(&file).unwrap();
        let (header, samples) = mri_nifti::read_image_stream(bytes.as_slice(), 120).unwrap();
        assert_eq!(samples, series.voxels());
        assert_eq!(header.shape, series.shape());
        assert_eq!(header.timing, Some(series.timing));
        assert_eq!(header.geometry, series.geometry);
        let mut seen = 0;
        let visited = mri_nifti::visit_frames(&file, |i, frame| {
            assert_eq!(i, seen);
            assert!(frame == &series.volume(i).unwrap());
            seen += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(seen, 5);
        assert_eq!(visited, header);
        let stopped = mri_nifti::visit_frames(&file, |i, _| {
            assert_eq!(i, 0);
            Err("stopped".into())
        })
        .unwrap_err();
        assert_eq!(stopped.to_string(), "stopped");
        assert!(mri_nifti::read_stream(bytes.as_slice(), 120).is_err());
        assert!(mri_nifti::read_image_stream(bytes.as_slice(), 119).is_err());
        assert!(mri_nifti::read_image_stream(&bytes[..bytes.len() - 1], 120).is_err());
        assert!(
            mri_nifti::read_image_stream([bytes.as_slice(), &[0]].concat().as_slice(), 120)
                .is_err()
        );
        if name == "series.nii" {
            let error = mri_nifti::read_image_stream(&bytes[..348], 119).unwrap_err();
            assert!(error.to_string().contains("voxel limit"));
        }
        fs::write(&file, [bytes.as_slice(), &[0]].concat()).unwrap();
        assert!(mri_nifti::visit_frames(&file, |_, _| Ok(())).is_err());
        fs::write(&file, &bytes[..bytes.len() - 4]).unwrap();
        assert!(mri_nifti::visit_frames(&file, |_, _| Ok(())).is_err());
        assert!(read_series(&file).is_err());
    }
}

#[test]
fn compressed_scaled_input_retains_both_transforms_in_raw_float_output() {
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;
    // Assemble the earlier NiBabel interoperability fixture directly from
    // NIfTI-1 offsets. Check exported bytes independently of the reader.
    let mut header = [0_u8; 352];
    header[..4].copy_from_slice(&348_i32.to_le_bytes());
    for (i, v) in [
        (40, 3_i16),
        (42, 4),
        (44, 5),
        (46, 3),
        (70, 4),
        (72, 16),
        (252, 1),
        (254, 2),
    ] {
        header[i..i + 2].copy_from_slice(&v.to_le_bytes());
    }
    for (i, v) in [
        (76, -1_f32),
        (80, 1.),
        (84, 1.25),
        (88, 2.5),
        (108, 352.),
        (112, 1.5),
        (116, -7.),
        (264, std::f32::consts::FRAC_1_SQRT_2),
        (268, 52.),
        (272, 20.),
        (276, 15.),
        (284, -1.25),
        (292, 52.),
        (296, 1.),
        (308, 20.),
        (320, -2.5),
        (324, 15.),
    ] {
        header[i..i + 4].copy_from_slice(&v.to_le_bytes());
    }
    header[123] = 2;
    header[344..348].copy_from_slice(b"n+1\0");
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("scaled.nii.gz");
    let mut gzip = GzEncoder::new(fs::File::create(&input).unwrap(), Compression::fast());
    gzip.write_all(&header).unwrap();
    let samples = (0_i16..60).map(|i| (i % 4) * 15 + (i / 4 % 5) * 3 + i / 20);
    for v in samples.clone() {
        gzip.write_all(&v.to_le_bytes()).unwrap();
    }
    gzip.finish().unwrap();
    let output = dir.path().join("float.nii");
    write(&output, &read(input).unwrap()).unwrap();
    let bytes = fs::read(output).unwrap();
    assert_eq!(&bytes[70..74], &[16, 0, 32, 0]);
    assert_eq!(&bytes[76..92], &header[76..92]);
    assert_eq!(&bytes[252..328], &header[252..328]);
    assert_eq!(bytes[123], 2);
    assert_eq!(bytes.len(), 352 + 60 * 4);
    for (v, &chunk) in samples.zip(bytes[352..].as_chunks::<4>().0) {
        assert_eq!(chunk, (f32::from(v) * 1.5 - 7.).to_le_bytes());
    }
}

#[test]
fn stream_detection_limits_and_truncated_gzip() {
    let dir = tempfile::tempdir().unwrap();
    let v = Volume::new([2, 2, 1], vec![1., 2., -4., 6.]).unwrap();
    for name in ["sample.nii", "sample.nii.gz"] {
        let path = dir.path().join(name);
        write(&path, &v).unwrap();
        let bytes = fs::read(&path).unwrap();
        assert!(mri_nifti::read_stream(bytes.as_slice(), 4).unwrap() == v);
        let (header, samples) = mri_nifti::read_image_stream(bytes.as_slice(), 4).unwrap();
        assert_eq!(header.timing, None);
        assert_eq!(samples, v.voxels());
        assert!(mri_nifti::read_stream(bytes.as_slice(), 3).is_err());
        assert!(mri_nifti::read_stream(&bytes[..bytes.len() - 1], 4).is_err());
        assert!(mri_nifti::read_stream([bytes.as_slice(), &[0]].concat().as_slice(), 4).is_err());
    }
    let mut header = fs::read(dir.path().join("sample.nii")).unwrap();
    header.truncate(348);
    assert!(
        mri_nifti::read_stream(header.as_slice(), 3)
            .err()
            .unwrap()
            .to_string()
            .contains("voxel limit")
    );
}
