use mri_nifti::{
    read_frame, read_header, read_image, read_image_stream, read_series, visit_series,
};
use std::fs;

fn header(shape: [i16; 4]) -> [u8; 368] {
    let mut bytes = [0; 368];
    bytes[..4].copy_from_slice(&348_i32.to_le_bytes());
    for (index, value) in [4, shape[0], shape[1], shape[2], shape[3]]
        .into_iter()
        .enumerate()
    {
        let offset = 40 + index * 2;
        bytes[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }
    bytes[70..72].copy_from_slice(&4_i16.to_le_bytes());
    bytes[72..74].copy_from_slice(&16_i16.to_le_bytes());
    bytes[108..112].copy_from_slice(&368_f32.to_le_bytes());
    bytes[112..116].copy_from_slice(&2_f32.to_le_bytes());
    bytes[116..120].copy_from_slice(&(-1_f32).to_le_bytes());
    bytes[344..348].copy_from_slice(b"n+1\0");
    bytes
}

#[test]
fn larger_headers_allow_frame_access_but_never_a_full_buffer() {
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("large.nii");
    // Upper streaming boundary, with only frame zero present.
    let mut bytes = header([256, 256, 2, 16384]).to_vec();
    bytes.extend_from_slice(&7_i16.to_le_bytes());
    bytes.resize(368 + 2 * 131072, 0);
    fs::write(&input, &bytes).unwrap();
    let h = read_header(&input).unwrap();
    assert_eq!(
        h.shape.iter().product::<usize>(),
        mri_nifti::MAX_STREAM_SAMPLES
    );
    assert_eq!(read_frame(&input, 0).unwrap().get([0; 3]), Some(13.));
    assert!(read_frame(&input, 1).is_err());
    assert!(read_frame(&input, usize::MAX).is_err());
    let mut count = 0;
    assert!(
        visit_series(&input, |_, _| {
            count += 1;
            Ok(())
        })
        .is_err()
    );
    assert_eq!(count, 1);
    assert!(read_series(&input).is_err());
    for error in [
        read_image(&input).unwrap_err(),
        read_image_stream(bytes.as_slice(), usize::MAX).unwrap_err(),
    ] {
        assert!(error.to_string().contains("voxel limit"));
    }
    for dims in [
        [256, 256, 2, 16385],
        [256, 256, 2049, 1],
        [1, 1, 1, 0],
        [1, 1, 1, -1],
    ] {
        fs::write(&input, header(dims)).unwrap();
        assert!(read_header(&input).is_err());
        assert!(visit_series(&input, |_, _| panic!("invalid dimensions")).is_err());
    }
}

#[test]
fn seek_and_gzip_skip_use_the_same_offset_and_scaled_multibyte_samples() {
    use flate2::{Compression, write::GzEncoder};
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let mut data = header([2, 1, 1, 3]).to_vec();
    for value in [1_i16, 2, 3, 4, -9, 12] {
        data.extend_from_slice(&value.to_le_bytes());
    }
    let plain = dir.path().join("input.nii");
    let zipped = dir.path().join("input.nii.gz");
    fs::write(&plain, &data).unwrap();
    let mut gzip = GzEncoder::new(fs::File::create(&zipped).unwrap(), Compression::fast());
    gzip.write_all(&data).unwrap();
    gzip.finish().unwrap();
    for path in [plain, zipped] {
        assert_eq!(read_frame(&path, 2).unwrap().voxels(), &[-19., 23.]);
        assert!(read_frame(&path, 3).is_err());
        let mut samples = Vec::new();
        visit_series(&path, |_, frame| {
            samples.extend_from_slice(frame.voxels());
            Ok(())
        })
        .unwrap();
        assert_eq!(samples, [1., 3., 5., 7., -19., 23.]);
    }
}
