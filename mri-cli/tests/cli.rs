use std::process::Command;

#[test]
fn synthetic_pipeline() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str], success: bool| {
        let result = Command::new(env!("CARGO_BIN_EXE_mri-cli"))
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(result.status.success(), success, "{args:?}: {result:?}");
        String::from_utf8(result.stdout).unwrap()
    };
    assert!(run(&["fake", "--help"], true).contains("--seed"));
    run(&["fake", "--shape", "0,1,2"], false);
    run(&["fake", "--output", "x.dcm"], false);
    let args = ["fake", "--shape", "8,9,10", "--seed", "42"];
    run(&args, true);
    run(&args, false);
    run(&["convert", "phantom.nii.gz", "test.nii"], true);
    assert!(run(&["info", "test.nii"], true).contains("8 × 9 × 10"));
    run(&["normalize", "test.nii", "scaled.nii"], true);
    run(
        &["threshold", "scaled.nii", "mask.nii.gz", "--cutoff", "0.5"],
        true,
    );
    let mask = mri_nifti::read(dir.path().join("mask.nii.gz")).unwrap();
    assert!(mask.voxels().iter().all(|&v| v == 0. || v == 1.));
    assert!(mask.voxels().contains(&0.) && mask.voxels().contains(&1.));
    run(
        &["threshold", "scaled.nii", "bad.nii", "--cutoff", "NaN"],
        false,
    );
    assert!(!dir.path().join("bad.nii").exists());
}

#[test]
fn masked_processing_commands() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_mri-cli"))
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap()
    };
    let ok = |args: &[&str]| {
        let result = run(args);
        assert!(result.status.success(), "{args:?} {result:?}");
        String::from_utf8(result.stdout).unwrap()
    };
    ok(&["fake", "-o", "data.nii", "--shape", "8,10,12"]);
    ok(&["threshold", "data.nii", "mask.nii.gz", "--cutoff", "40"]);
    let summary = ok(&["stats", "data.nii", "--mask", "mask.nii.gz"]);
    assert!(summary.contains("std_dev:") && !summary.contains("count: 960\n"));
    let common = [
        "normalize",
        "data.nii",
        "z.nii",
        "--mask",
        "mask.nii.gz",
        "--zscore",
        "--report",
    ];
    assert!(ok(&common).contains("mean:"));
    let roi = mri_nifti::read(dir.path().join("mask.nii.gz")).unwrap();
    let z = mri_nifti::read(dir.path().join("z.nii")).unwrap();
    let stats = mri_process::region_stats(&z, Some(&roi)).unwrap();
    assert!((stats.std_dev - 1.).abs() < 1e-6);
    assert!(
        ok(&[
            "normalize",
            "data.nii",
            "p.nii",
            "--percentiles",
            "2",
            "98",
            "--report"
        ])
        .contains("low:")
    );
    ok(&["smooth", "data.nii", "blur.nii.gz", "--fwhm-mm", "2.5"]);
    assert!(ok(&["overlap", "mask.nii.gz", "mask.nii.gz"]).contains("dice: 1\n"));
    assert_eq!(
        run(&[
            "normalize",
            "data.nii",
            "bad.nii",
            "--percentiles",
            "2",
            "98",
            "--zscore"
        ])
        .status
        .code(),
        Some(2)
    );
    assert_eq!(
        run(&["smooth", "data.nii", "bad.nii", "--fwhm-mm", "0"])
            .status
            .code(),
        Some(1)
    );
    assert!(!dir.path().join("bad.nii").exists());
}
