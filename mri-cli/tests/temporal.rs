use mri_core::Series;
use mri_nifti::{read, write, write_series};
use std::{fs, path::Path, process::Command};

fn run(dir: &Path, args: &[&str], expected: i32) -> Vec<u8> {
    let out = Command::new(env!("CARGO_BIN_EXE_mri-cli"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(expected), "{args:?} {out:?}");
    assert_eq!(out.stderr.is_empty(), expected == 0);
    if expected != 0 || args[0] == "temporal" {
        assert!(out.stdout.is_empty());
    }
    out.stdout
}

#[test]
fn temporal_maps_preserve_geometry_and_use_the_population_denominator() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let mut series = Series::new([2, 1, 1, 3], vec![-3., 5., 0., 5., 3., 5.]).unwrap();
    series.geometry.affine[1][3] = -14.;
    series.timing.step = 5.;
    write_series(dir.join("scan.nii.gz"), &series).unwrap();
    for (stat, expected) in [
        ("mean", [0., 5.]),
        ("std-dev", [6_f32.sqrt(), 0.]),
        ("min", [-3., 5.]),
        ("max", [3., 5.]),
    ] {
        let file = format!("{stat}.nii.gz");
        run(dir, &["temporal", "scan.nii.gz", &file, "--stat", stat], 0);
        let map = read(dir.join(&file)).unwrap();
        assert_eq!(map.geometry, series.geometry);
        assert_eq!(map.shape(), [2, 1, 1]);
        assert_eq!(map.voxels(), expected);
    }
    run(dir, &["temporal", "scan.nii.gz", "default.nii"], 0);
    assert_eq!(read(dir.join("default.nii")).unwrap().voxels(), [0., 5.]);
    run(
        dir,
        &["temporal", "scan.nii.gz", "default.nii", "--stat", "max"],
        1,
    );
    assert_eq!(read(dir.join("default.nii")).unwrap().voxels(), [0., 5.]);
    run(dir, &["temporal", "default.nii", "invalid.nii"], 1);
    assert!(!dir.join("invalid.nii").exists());
}

#[test]
fn late_failures_leave_no_reports_maps_or_masks() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let mut series = Series::new([2, 1, 1, 3], vec![1.; 6]).unwrap();
    write_series(dir.join("bad-crc.nii.gz"), &series).unwrap();
    let mut bytes = fs::read(dir.join("bad-crc.nii.gz")).unwrap();
    let crc = bytes.len() - 8;
    bytes[crc] ^= 1;
    fs::write(dir.join("bad-crc.nii.gz"), bytes).unwrap();
    series.voxels_mut()[5] = f32::NAN;
    write_series(dir.join("nan.nii"), &series).unwrap();
    for file in ["bad-crc.nii.gz", "nan.nii"] {
        run(
            dir,
            &["series-info", file, "--voxel", "0", "0", "0", "--json"],
            1,
        );
        run(dir, &["temporal", file, "map.nii"], 1);
        run(
            dir,
            &[
                "roi",
                file,
                "--from",
                "0",
                "0",
                "0",
                "--to",
                "0",
                "0",
                "0",
                "--mask-output",
                "mask.nii",
                "--json",
            ],
            1,
        );
        assert!(!dir.join("map.nii").exists());
        assert!(!dir.join("mask.nii").exists());
    }
}

// Run with cargo test --release -p mri-cli --test temporal.
#[test]
#[cfg_attr(
    debug_assertions,
    ignore = "streams over 400 million samples across three CLI runs"
)]
fn above_the_full_buffer_limit() {
    use std::io::{Seek, SeekFrom, Write};
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    // Use an ordinary 3-D header for the spatial transform. Extend it into
    // a sparse 4-D uint8 series with a marker at the very last voxel.
    let base = dir.join("base.nii");
    write(&base, &mri_core::Volume::new([1, 1, 1], vec![0.]).unwrap()).unwrap();
    let mut bytes = fs::read(base).unwrap();
    for (pos, value) in [
        (40, 4_i16),
        (42, 128),
        (44, 128),
        (46, 8),
        (48, 1025),
        (70, 2),
        (72, 8),
    ] {
        bytes[pos..pos + 2].copy_from_slice(&value.to_le_bytes());
    }
    bytes[112..116].copy_from_slice(&2_f32.to_le_bytes());
    bytes[116..120].copy_from_slice(&7_f32.to_le_bytes());
    let mut file = fs::File::create(dir.join("large.nii")).unwrap();
    file.write_all(&bytes[..352]).unwrap();
    file.seek(SeekFrom::Start(352 + 128 * 128 * 8 * 1025 - 1))
        .unwrap();
    file.write_all(&[2]).unwrap();
    drop(file);
    assert!(mri_nifti::read_series(dir.join("large.nii")).is_err());
    for args in [
        &[
            "series-info",
            "large.nii",
            "--voxel",
            "127",
            "127",
            "7",
            "--json",
        ][..],
        &[
            "roi",
            "large.nii",
            "--from",
            "127",
            "127",
            "7",
            "--to",
            "127",
            "127",
            "7",
            "--json",
        ],
    ] {
        let report: serde_json::Value = serde_json::from_slice(&run(dir, args, 0)).unwrap();
        let samples = report["signal"].as_array().unwrap();
        assert_eq!(samples.len(), 1025);
        assert!(samples[..1024].iter().all(|v| v == 7.));
        assert_eq!(samples[1024], 11.);
    }
    run(
        dir,
        &["temporal", "large.nii", "max.nii", "--stat", "max"],
        0,
    );
    let map = read(dir.join("max.nii")).unwrap();
    assert_eq!(map.get([0; 3]), Some(7.));
    assert_eq!(map.get([127, 127, 7]), Some(11.));
}
