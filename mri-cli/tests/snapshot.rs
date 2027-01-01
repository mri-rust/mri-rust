use mri_core::{Series, Volume};
use std::{fs, io::BufReader, path::Path, process::Command};

fn run(dir: &Path, args: &[&str], code: i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_mri-cli"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(code), "{args:?} {out:?}");
    assert!(out.stdout.is_empty());
    assert_eq!(out.stderr.is_empty(), code == 0);
}

fn decode(path: &Path, size: [u32; 2], color: png::ColorType) -> Vec<u8> {
    let file = fs::File::open(path).unwrap();
    let mut reader = png::Decoder::new(BufReader::new(file)).read_info().unwrap();
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let frame = reader.next_frame(&mut bytes).unwrap();
    assert_eq!([frame.width, frame.height], size);
    assert_eq!(frame.color_type, color);
    assert_eq!(frame.bit_depth, png::BitDepth::Eight);
    reader.finish().unwrap();
    let info = reader.info();
    assert!(info.uncompressed_latin1_text.is_empty());
    assert!(info.compressed_latin1_text.is_empty());
    assert!(info.utf8_text.is_empty());
    bytes
}

#[test]
fn anatomical_views_place_the_landmark_at_known_pixels() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    run(
        dir,
        &[
            "fake",
            "--landmark",
            "--shape",
            "8,8,6",
            "-o",
            "private.nii.gz",
        ],
        0,
    );
    // Voxel [4,2,3] is at [+4,0,0] mm on a grid whose axes point A,L,S.
    for (plane, slice, size, white) in [
        ("axial", "3", [11, 8], vec![(7, 3)]),
        ("coronal", "4", [8, 9], vec![(5, 3)]),
        ("sagittal", "2", [8, 12], vec![(4, 4), (4, 5)]),
    ] {
        let name = format!("{plane}.png");
        run(
            dir,
            &[
                "snapshot",
                "private.nii.gz",
                &name,
                "--plane",
                plane,
                "--slice",
                slice,
                "--window",
                "100",
                "200",
            ],
            0,
        );
        let pixels = decode(&dir.join(name), size, png::ColorType::Grayscale);
        for (pos, pixel) in pixels.into_iter().enumerate() {
            let w = size[0] as usize;
            assert_eq!(
                pixel,
                if white.contains(&(pos % w, pos / w)) {
                    255
                } else {
                    0
                },
                "{plane} {pos}"
            );
        }
    }
}

#[test]
fn four_dimensional_montage_requires_a_frame_and_preserves_existing_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let series = Series::new([2, 1, 2, 2], vec![0., 0., 0., 0., -2., -1., 0., 1.]).unwrap();
    mri_nifti::write_series(dir.join("series.nii.gz"), &series).unwrap();
    let path = dir.join("grid.png");
    for args in [
        &["snapshot", "series.nii.gz", "grid.png"][..],
        &["snapshot", "series.nii.gz", "grid.png", "--frame", "2"],
        &[
            "snapshot",
            "series.nii.gz",
            "grid.png",
            "--frame",
            "1",
            "--slice",
            "2",
        ],
        &[
            "snapshot",
            "series.nii.gz",
            "grid.png",
            "--frame",
            "1",
            "--grid",
            "0",
            "1",
        ],
    ] {
        run(dir, args, 1);
        assert!(!path.exists());
    }
    run(
        dir,
        &[
            "snapshot",
            "series.nii.gz",
            "grid.png",
            "--slice",
            "1",
            "--grid",
            "1",
            "1",
        ],
        2,
    );
    run(
        dir,
        &["snapshot", "series.nii.gz", "invalid.jpg", "--frame", "0"],
        1,
    );
    assert_eq!(fs::read_dir(dir).unwrap().count(), 1);
    run(
        dir,
        &[
            "snapshot",
            "series.nii.gz",
            "grid.png",
            "--frame",
            "1",
            "--grid",
            "2",
            "1",
            "--window",
            "-1",
            "1",
        ],
        0,
    );
    run(
        dir,
        &["snapshot", "series.nii.gz", "grid.png", "--frame", "0"],
        1,
    );
    assert_eq!(
        decode(&path, [4, 1], png::ColorType::Grayscale),
        [0, 0, 128, 255]
    );
    assert_eq!(fs::read_dir(dir).unwrap().count(), 2);
}

#[test]
fn shifted_mask_requires_explicit_alignment_and_preserves_binary_labels() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let base = Volume::new([3, 1, 1], vec![0., 1., 2.]).unwrap();
    let mut mask = Volume::new([3, 1, 1], vec![1., 0., 1.]).unwrap();
    mask.geometry.affine[0][3] = 1.;
    mri_nifti::write(dir.join("image.nii"), &base).unwrap();
    mri_nifti::write(dir.join("mask.nii"), &mask).unwrap();
    run(
        dir,
        &["snapshot", "image.nii", "out.png", "--mask", "mask.nii"],
        1,
    );
    assert!(!dir.join("out.png").exists());
    run(
        dir,
        &[
            "resample",
            "mask.nii",
            "aligned.nii",
            "--reference",
            "image.nii",
            "--method",
            "nearest",
        ],
        0,
    );
    let aligned = mri_nifti::read(dir.join("aligned.nii")).unwrap();
    assert_eq!(aligned.voxels(), [0., 1., 0.]);
    run(
        dir,
        &["snapshot", "image.nii", "out.png", "--mask", "aligned.nii"],
        0,
    );
    assert_eq!(
        decode(&dir.join("out.png"), [3, 1], png::ColorType::Rgb),
        [0, 0, 0, 192, 128, 64, 255, 255, 255]
    );
}
