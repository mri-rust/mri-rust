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

#[test]
fn sweep_reports_the_analytic_null_independently_of_the_sampling_grid() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    let base = [
        "flair",
        "sweep",
        "--t1-ms",
        "4000",
        "--t2-ms",
        "2000",
        "--inversion-factor",
        "0.8",
    ];
    let report = |extra: &[&str]| -> Value {
        serde_json::from_str(&run(d, &[&base[..], extra].concat(), 0)).unwrap()
    };
    let curve = report(&["--samples", "3"]);
    assert_eq!(curve["model"], "partial_ir_magnitude");
    assert_eq!(curve["inversion_factor"], 0.8);
    assert!(curve.get("ti_ms").is_none());
    assert_eq!(curve["null_in_range"], true);
    assert!((curve["null_ti_ms"].as_f64().unwrap() - 2027.336698427181).abs() < 1e-9);
    let samples = curve["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 3);
    for (point, ti) in samples.iter().zip([500., 2250., 4000.]) {
        assert_eq!(point["ti_ms"], ti);
        let signed = point["signed_signal"].as_f64().unwrap();
        assert_eq!(signed < 0., ti < 2027.);
        assert_eq!(signed.abs(), point["signal"].as_f64().unwrap());
    }
    let outside = report(&["--range-ms", "500", "800", "--samples", "2"]);
    assert_eq!(outside["null_in_range"], false);
    assert_eq!(outside["null_ti_ms"], curve["null_ti_ms"]);
    let off = report(&["--pd", "0", "--samples", "2"]);
    assert_eq!(off["null_ti_ms"], Value::Null);
    let infeasible = report(&["--range-ms", "10", "20", "--tr-ms", "200", "--te-ms", "150"]);
    assert_eq!(infeasible["null_ti_ms"], Value::Null);
    for args in [
        &["--samples", "4097"][..],
        &["--range-ms", "200", "100"],
        &["--range-ms", "500", "8900"],
    ] {
        assert!(run(d, &[&base[..], args].concat(), 1).is_empty());
    }
    assert!(run(d, &[&base[..], &["--ti-ms", "1000"]].concat(), 2).is_empty());
}

#[test]
fn partial_inversion_agrees_across_phantom_scalar_and_map_commands() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    for factor in ["0", "1.1", "NaN"] {
        run(d, &["fake", "--flair", "--inversion-factor", factor], 1);
    }
    run(d, &["fake", "--inversion-factor", "0.8"], 1);
    assert_eq!(fs::read_dir(d).unwrap().count(), 0);
    for map in ["t1", "t2", "pd"] {
        run(
            d,
            &[
                "fake",
                "--map",
                map,
                "--shape",
                "128,128,1",
                "-o",
                &format!("{map}.nii"),
            ],
            0,
        );
    }
    let options = ["--inversion-factor", "0.8", "--ti-ms", "1000"];
    let scalar: Value = serde_json::from_str(&run(
        d,
        &[
            &["flair", "signal", "--t1-ms", "4000", "--t2-ms", "2000"][..],
            &options,
        ]
        .concat(),
        0,
    ))
    .unwrap();
    assert_eq!(scalar["model"], "partial_ir_magnitude");
    assert!(scalar["signed_signal"].as_f64().unwrap() < 0.);
    run(
        d,
        &[
            &[
                "fake",
                "--flair",
                "--shape",
                "128,128,1",
                "-o",
                "direct.nii",
            ][..],
            &options,
        ]
        .concat(),
        0,
    );
    let maps = [
        "flair",
        "synthesize",
        "result.nii",
        "--t1",
        "t1.nii",
        "--t2",
        "t2.nii",
        "--pd",
        "pd.nii",
        "--report",
    ];
    let report: Value = serde_json::from_str(&run(d, &[&maps[..], &options].concat(), 0)).unwrap();
    assert_eq!(report["inversion_factor"], 0.8);
    assert_eq!(report["model"], scalar["model"]);
    let direct = read(d.join("direct.nii")).unwrap();
    assert!(direct == read(d.join("result.nii")).unwrap());
    assert_eq!(
        direct.get([73, 64, 0]).unwrap(),
        scalar["signal"].as_f64().unwrap() as f32
    );
    run(
        d,
        &[
            "fake",
            "--flair",
            "--shape",
            "128,128,1",
            "--inversion-factor",
            "0.8",
            "-o",
            "tuned.nii",
        ],
        0,
    );
    assert!(read(d.join("tuned.nii")).unwrap().get([73, 64, 0]).unwrap() < 1e-12);
}
