use mri_nifti::read;
use serde_json::Value;
use std::{fs, path::Path, process::Command};

fn run(dir: &Path, args: &[&str], code: i32) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_mri-cli"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(code), "{args:?} {out:?}");
    assert_eq!(out.stderr.is_empty(), code == 0);
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn noiseless_phantom_matches_all_three_quantitative_maps() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    for map in ["t1", "t2", "pd"] {
        let path = format!("{map}.nii.gz");
        assert!(
            run(
                d,
                &["fake", "--map", map, "--shape", "128,128,5", "-o", &path],
                0
            )
            .is_empty()
        );
    }
    run(
        d,
        &[
            "fake",
            "--flair",
            "--shape",
            "128,128,5",
            "-o",
            "phantom.nii",
        ],
        0,
    );
    let args = [
        "flair",
        "synthesize",
        "rebuilt.nii",
        "--t1",
        "t1.nii.gz",
        "--t2",
        "t2.nii.gz",
        "--pd",
        "pd.nii.gz",
        "--report",
    ];
    let report: Value = serde_json::from_str(&run(d, &args, 0)).unwrap();
    assert_eq!(report["pd_map"], true);
    assert!((report["ti_ms"].as_f64().unwrap() - 2371.76248657).abs() < 1e-6);
    let direct = read(d.join("phantom.nii")).unwrap();
    assert!(read(d.join("rebuilt.nii")).unwrap() == direct);
    assert!(direct.get([73, 64, 2]).unwrap() < 1e-12);
    assert!(direct.get([89, 70, 2]).unwrap() > direct.get([64, 64, 2]).unwrap());
    assert!(run(d, &args, 1).is_empty());
    assert!(read(d.join("rebuilt.nii")).unwrap() == direct);
    run(
        d,
        &[
            "fake",
            "--flair",
            "--ti-ms",
            "1000",
            "--shape",
            "128,128,5",
            "-o",
            "early.nii",
        ],
        0,
    );
    let early = read(d.join("early.nii")).unwrap();
    assert!((early.get([73, 64, 2]).unwrap() - 0.43014818).abs() < 1e-7);
}

#[test]
fn flair_reports_explicit_timing_and_rejects_conflicts_without_writing() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    assert_eq!(run(d, &["flair"], 0), run(d, &["flair", "--help"], 0));
    let args = [
        "flair",
        "signal",
        "--t1-ms",
        "1000",
        "--t2-ms",
        "100",
        "--tr-ms",
        "5000",
        "--te-ms",
        "50",
        "--null-t1-ms",
        "1000",
    ];
    let report: Value = serde_json::from_str(&run(d, &args, 0)).unwrap();
    assert_eq!(report["tr_ms"], 5000.);
    assert_eq!(report["te_ms"], 50.);
    assert!(report["signal"].as_f64().unwrap() < 1e-12);
    for args in [
        &["fake", "--flair", "--seed", "3"][..],
        &["fake", "--flair", "--map", "t1"],
        &["fake", "--map", "t2", "--landmark"],
        &["fake", "--flair", "--frames", "2"],
        &["fake", "--flair", "--ti-ms", "1000", "--null-t1-ms", "1000"],
    ] {
        run(d, args, 2);
    }
    for args in [
        &["fake", "--flair", "--tr-ms", "200", "--ti-ms", "150"][..],
        &["fake", "--flair", "--null-t1-ms", "NaN"],
        &["fake", "--ti-ms", "1000"],
        &["fake", "--map", "pd", "--te-ms", "10"],
    ] {
        run(d, args, 1);
    }
    assert_eq!(fs::read_dir(d).unwrap().count(), 0);
}
