use mri_core::{Series, Timing, Volume};
use mri_nifti::{write, write_series};
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mri-cli"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn report(dir: &Path, args: &[&str]) -> Value {
    let output = run(dir, args);
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    assert_eq!(output.stdout.iter().filter(|&&c| c == b'\n').count(), 1);
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn info_separates_header_and_payload_without_disclosing_text() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let file = dir.join("private.nii");
    let data = Volume::new([2, 1, 1], vec![1., 3.]).unwrap();
    write(&file, &data).unwrap();
    let mut bytes = fs::read(&file).unwrap();
    bytes[148..158].copy_from_slice(b"hidden-123");
    fs::write(&file, &bytes).unwrap();

    let mut expected = json!({"shape":[2,1,1], "datatype":"float32",
        "spacing":[1.0,1.0,1.0], "units":"mm", "qform_code":0, "sform_code":2});
    let header = ["info", "--header-only", "--json", "private.nii"];
    assert_eq!(report(dir, &header), expected);
    assert_eq!(
        String::from_utf8(run(dir, &["info", "private.nii"]).stdout).unwrap(),
        "shape: 2 × 1 × 1\nspacing: 1 × 1 × 1 mm\nmin: 1\nmax: 3\nmean: 2\n"
    );
    expected["stats"] = json!({"min":1.0,"max":3.0,"mean":2.0});
    assert_eq!(report(dir, &["info", "private.nii", "--json"]), expected);

    fs::write(&file, &bytes[..348]).unwrap();
    assert!(report(dir, &header).get("stats").is_none());
    let full = run(dir, &["info", "private.nii", "--json"]);
    assert_eq!(full.status.code(), Some(1));
    assert!(full.stdout.is_empty());
    fs::write(&file, &bytes[..347]).unwrap();
    let short = run(dir, &header);
    assert_eq!(short.status.code(), Some(1));
    assert!(short.stdout.is_empty());
}

#[test]
fn series_header_timing_and_signal_are_independent() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let mut series = Series::new([2, 1, 1, 2], vec![4., 1., 4., 3.]).unwrap();
    series.timing = Timing {
        step: 2.,
        offset: 0.5,
        units: 8,
    };
    write_series(dir.join("series.nii.gz"), &series).unwrap();
    let header = report(dir, &["info", "series.nii.gz", "--header-only", "--json"]);
    assert_eq!(header["shape"], json!([2, 1, 1, 2]));
    assert_eq!(
        header["timing"],
        json!({"step":2.0,"offset":0.5,"units":"s"})
    );
    assert!(header.get("stats").is_none());
    let signal = |x| {
        report(
            dir,
            &[
                "series-info",
                "series.nii.gz",
                "--voxel",
                x,
                "0",
                "0",
                "--json",
            ],
        )
    };
    assert_eq!(signal("0").get("tsnr"), Some(&Value::Null));
    let s = signal("1");
    assert_eq!(s["timing"], header["timing"]);
    assert_eq!(s["tsnr"], 2.);
    assert_eq!(s["voxel"], json!([1, 0, 0]));
    assert_eq!(s["signal"], json!([1.0, 3.0]));
    fs::write(dir.join("bvals"), "0 1000").unwrap();
    fs::write(dir.join("bvecs"), "0 1\n0 0\n0 0").unwrap();
    let gradients = report(
        dir,
        &[
            "series-info",
            "series.nii.gz",
            "--bvals",
            "bvals",
            "--bvecs",
            "bvecs",
            "--json",
        ],
    );
    assert_eq!(gradients["low_b_frames"], 1);
    assert_eq!(gradients["gradients"], 2);
    assert!(gradients.get("signal").is_none());
}

#[test]
fn masked_reports_and_missing_options() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for (name, values) in [
        ("image.nii", vec![3., 5., 9.]),
        ("mask.nii", vec![1., 1., 0.]),
        ("other.nii", vec![0., 1., 1.]),
    ] {
        write(dir.join(name), &Volume::new([3, 1, 1], values).unwrap()).unwrap();
    }
    assert_eq!(
        report(dir, &["stats", "image.nii", "--mask", "mask.nii", "--json"]),
        json!({"min":3.0,"max":5.0,"count":2,"mean":4.0,"std_dev":1.0})
    );
    assert_eq!(
        report(dir, &["overlap", "mask.nii", "other.nii", "--json"]),
        json!({"first":2,"second":2,"intersection":1,"union":3,"dice":0.5,"jaccard":1./3.})
    );
    let missing = run(dir, &["clean-mask", "mask.nii", "out.nii"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(
        String::from_utf8(missing.stderr)
            .unwrap()
            .contains("--largest")
    );
    assert!(!dir.join("out.nii").exists());
}

#[test]
fn landmark_survives_conversion_and_threshold_at_the_expected_position() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for args in [
        &[
            "fake",
            "--landmark",
            "--seed",
            "12",
            "--shape",
            "8,8,6",
            "-o",
            "marker.nii.gz",
        ][..],
        &["convert", "marker.nii.gz", "marker.nii"],
        &["threshold", "marker.nii", "mask.nii.gz", "--cutoff", "200"],
    ] {
        let output = run(dir, args);
        assert!(output.status.success(), "{output:?}");
    }
    let original = mri_fake::phantom([8, 8, 6], 12).unwrap();
    for path in ["marker.nii.gz", "marker.nii", "mask.nii.gz"] {
        let data = mri_nifti::read(dir.join(path)).unwrap();
        let is_mask = path == "mask.nii.gz";
        for (index, &value) in data.voxels().iter().enumerate() {
            let expected = match (index == 4 + 8 * (2 + 8 * 3), is_mask) {
                (true, true) => 1.,
                (true, false) => 200.,
                (false, true) => 0.,
                (false, false) => original.voxels()[index],
            };
            assert_eq!(value, expected);
        }
        let position = report(dir, &["coords", path, "--voxel", "4", "2", "3", "--json"]);
        assert_eq!(position["world_mm"], json!([4., 0., 0.]));
        assert_eq!(position["orientation"], "ALS");
        assert_eq!(position["source"], "sform");
        assert_eq!(position["spacing_mm"], json!([1.5, 2., 3.]));
    }
    let inverse = report(
        dir,
        &[
            "coords",
            "mask.nii.gz",
            "--world-mm",
            "-1",
            "-1.5",
            "3",
            "--json",
        ],
    );
    assert_eq!(inverse["voxel"], json!([3., 4.5, 4.]));
    for args in [
        &["fake", "--landmark", "--biased"][..],
        &["fake", "--landmark", "--frames", "3"],
        &[
            "coords",
            "marker.nii",
            "--voxel",
            "0",
            "0",
            "0",
            "--world-mm",
            "0",
            "0",
            "0",
        ],
        &["coords", "marker.nii", "--world-mm", "0", "0"],
    ] {
        assert_eq!(run(dir, args).status.code(), Some(2));
    }
}

#[test]
fn coords_uses_only_the_header_and_never_invents_an_orientation() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let path = dir.join("private.nii");
    let mut series = Series::new([2, 2, 2, 3], vec![0.; 24]).unwrap();
    series.geometry.qform_code = 1;
    series.geometry.offset = [0., 3., 4.];
    write_series(&path, &series).unwrap();
    let mut header = fs::read(&path).unwrap();
    header.truncate(348);
    fs::write(&path, &header).unwrap();
    let args = ["coords", "private.nii", "--json"];
    let info = report(dir, &args);
    assert_eq!(info["shape"], json!([2, 2, 2]));
    assert_eq!(info["max_corner_difference_mm"], 5.);
    assert_eq!(info["orientation"], "RAS");
    assert!(!info.to_string().contains("private"));
    let outside = report(
        dir,
        &[
            "coords",
            "private.nii",
            "--voxel",
            "-1.5",
            "5",
            "10",
            "--json",
        ],
    );
    assert_eq!(outside["world_mm"], json!([-1.5, 5., 10.]));
    let nonfinite = run(
        dir,
        &[
            "coords",
            "private.nii",
            "--world-mm",
            "0",
            "NaN",
            "0",
            "--json",
        ],
    );
    assert_eq!(nonfinite.status.code(), Some(1));
    assert!(nonfinite.stdout.is_empty());
    header[252..256].fill(0);
    fs::write(&path, &header).unwrap();
    let unknown = report(dir, &args);
    assert_eq!(unknown.get("orientation"), Some(&Value::Null));
    assert!(unknown.get("world_mm").is_none());
    let text = run(dir, &["coords", "private.nii"]);
    assert!(
        String::from_utf8(text.stdout)
            .unwrap()
            .contains("orientation: unknown")
    );
    let fail = run(
        dir,
        &["coords", "private.nii", "--voxel", "0", "0", "0", "--json"],
    );
    assert_eq!(fail.status.code(), Some(1));
    assert!(fail.stdout.is_empty());
}

#[test]
fn roi_reports_frame_means_and_writes_a_reusable_spatial_mask() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let mut series = Series::new([3, 2, 2, 2], (0..24).map(|i| i as f32).collect()).unwrap();
    series.geometry.affine = [[0., -2., 0., 8.], [1.5, 0., 0., -6.], [0., 0., 3., -9.]];
    write_series(dir.join("case.nii.gz"), &series).unwrap();
    let args = [
        "roi",
        "case.nii.gz",
        "--from",
        "2",
        "0",
        "1",
        "--to",
        "1",
        "1",
        "1",
        "--mask-output",
        "box.nii",
        "--json",
    ];
    let result = report(dir, &args);
    assert_eq!(
        result,
        json!({"from":[1,0,1],"to":[2,1,1],"count":4,
        "volume_mm3":36., "signal":[9.,21.], "mean":15., "std_dev":6., "tsnr":2.5})
    );
    assert!(!run(dir, &args).status.success());
    let mask = mri_nifti::read(dir.join("box.nii")).unwrap();
    assert_eq!(mask.geometry, series.geometry);
    let first = series.volume(0).unwrap();
    let stats = mri_process::region_stats(&first, Some(&mask)).unwrap();
    assert_eq!((stats.count, stats.mean), (4, 9.));
    write(dir.join("first.nii"), &first).unwrap();
    let single = report(
        dir,
        &[
            "roi",
            "first.nii",
            "--from",
            "2",
            "1",
            "1",
            "--to",
            "2",
            "1",
            "1",
            "--json",
        ],
    );
    assert_eq!(single["signal"], json!([11.]));
    assert_eq!(single["volume_mm3"], 9.);
    assert_eq!(single["tsnr"], Value::Null);
    let bad = run(
        dir,
        &[
            "roi",
            "first.nii",
            "--from",
            "0",
            "0",
            "0",
            "--to",
            "3",
            "1",
            "1",
            "--mask-output",
            "bad.nii",
            "--json",
        ],
    );
    assert!(!bad.status.success());
    assert!(bad.stdout.is_empty());
    assert!(!dir.join("bad.nii").exists());
}
