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
