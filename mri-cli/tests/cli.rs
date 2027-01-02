use std::process::Command;

#[test]
fn first_launch_prints_help_and_invalid_commands_still_fail() {
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_mri-cli"))
            .args(args)
            .output()
            .unwrap()
    };
    let first = run(&[]);
    assert!(first.status.success());
    assert!(first.stderr.is_empty());
    assert!(!first.stdout.is_empty());
    assert_eq!(first.stdout, run(&["--help"]).stdout);
    assert_eq!(run(&["unknown-command"]).status.code(), Some(2));
}

#[test]
fn bare_fake_prints_long_help_without_creating_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_mri-cli"))
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap()
    };
    let bare = run(&["fake"]);
    let explicit = run(&["fake", "--help"]);
    assert!(bare.status.success());
    assert!(bare.stderr.is_empty());
    assert!(!bare.stdout.is_empty());
    assert_eq!(bare.stdout, explicit.stdout);
    assert_eq!(run(&["fake", "--unknown"]).status.code(), Some(2));
    assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    assert!(run(&["fake", "--shape", "2,2,2"]).status.success());
    assert!(dir.path().join("phantom.nii.gz").is_file());
    assert_eq!(run(&["fake"]).stdout, explicit.stdout);
}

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
    run(&["fake", "--moving"], false);
    run(&["fake", "--moving", "--frames", "4", "--landmark"], false);
    run(
        &[
            "fake",
            "--moving",
            "--frames",
            "4",
            "--shape",
            "8,8,6",
            "-o",
            "motion.nii.gz",
        ],
        true,
    );
    let motion = mri_nifti::read_series(dir.path().join("motion.nii.gz")).unwrap();
    assert_eq!(motion.timing.interval_seconds(), Some(0.25));
    assert_eq!(motion.signal([2, 4, 3]).unwrap()[0], 200.);
    assert_eq!(motion.signal([5, 4, 3]).unwrap()[2], 200.);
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

#[test]
fn series_commands_and_bad_sidecars() {
    let dir = tempfile::tempdir().unwrap();
    let run = |args: &[&str], ok: bool| {
        let result = Command::new(env!("CARGO_BIN_EXE_mri-cli"))
            .current_dir(dir.path())
            .args(args)
            .output()
            .unwrap();
        assert_eq!(result.status.success(), ok, "{args:?}: {result:?}");
        String::from_utf8(result.stdout).unwrap()
    };
    run(
        &[
            "fake",
            "--frames",
            "5",
            "--shape",
            "6,6,6",
            "-o",
            "series.nii.gz",
        ],
        true,
    );
    run(&["fake", "--biased", "--frames", "2"], false);
    let report = run(
        &["series-info", "series.nii.gz", "--voxel", "1", "2", "3"],
        true,
    );
    assert!(report.contains("6 × 6 × 6 × 5") && report.contains("signal:"));
    run(&["frame", "series.nii.gz", "one.nii", "--index", "2"], true);
    run(
        &[
            "resample",
            "one.nii",
            "out.nii",
            "--method",
            "linear",
            "--reference",
            "one.nii",
        ],
        true,
    );
    run(
        &["threshold", "out.nii", "mask.nii", "--cutoff", "10"],
        true,
    );
    run(&["clean-mask", "mask.nii", "big.nii", "--largest"], true);
    run(&["clean-mask", "mask.nii", "bad.nii"], false);
    run(&["denoise", "series.nii.gz", "clean.nii"], true);
    run(
        &["denoise", "series.nii.gz", "noise.nii", "--noise-only"],
        true,
    );
    assert_eq!(
        mri_nifti::read_series(dir.path().join("clean.nii"))
            .unwrap()
            .shape(),
        [6, 6, 6, 5]
    );
    std::fs::write(dir.path().join("bad.bval"), "0 1000").unwrap();
    std::fs::write(dir.path().join("bad.bvec"), "0 1\n0 0\n0 0").unwrap();
    run(
        &[
            "denoise",
            "series.nii.gz",
            "bad.nii",
            "--bvals",
            "bad.bval",
            "--bvecs",
            "bad.bvec",
        ],
        false,
    );
    assert!(!dir.path().join("bad.nii").exists());
}

#[test]
fn signal_and_zero_variance() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("tiny.nii");
    let series = mri_core::Series::new([2, 1, 1, 2], vec![1., 4., 3., 4.]).unwrap();
    mri_nifti::write_series(&file, &series).unwrap();
    let info = |x: &str| {
        let result = Command::new(env!("CARGO_BIN_EXE_mri-cli"))
            .arg("series-info")
            .arg(&file)
            .args(["--voxel", x, "0", "0"])
            .output()
            .unwrap();
        assert!(result.status.success());
        String::from_utf8(result.stdout).unwrap()
    };
    assert!(info("0").contains("mean: 2\nstd_dev: 1\ntsnr: 2"));
    let constant = info("1");
    assert!(constant.contains("tsnr: undefined") && constant.contains("step: 1 unknown"));
}

#[test]
fn clean_mask_removes_island_and_closes_hole() {
    let dir = tempfile::tempdir().unwrap();
    let mut truth = mri_core::Volume::new([12, 11, 10], vec![0.; 1320]).unwrap();
    truth.geometry.affine[2][2] = 2.;
    truth.geometry.spacing[2] = 2.;
    let index = |x: usize, y: usize, z: usize| x + 12usize * (y + 11usize * z);
    for z in 2..9 {
        for y in 2..9 {
            for x in 2..9 {
                truth.voxels_mut()[index(x, y, z)] = 1.;
            }
        }
    }
    let mut input = truth.clone();
    input.voxels_mut()[index(5, 5, 5)] = 0.;
    input.voxels_mut()[index(10, 10, 0)] = 1.;
    mri_nifti::write(dir.path().join("input.nii"), &input).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_mri-cli"))
        .current_dir(dir.path())
        .args([
            "clean-mask",
            "input.nii",
            "closed.nii",
            "--min-voxels",
            "5",
            "--close-mm",
            "1",
        ])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(mri_nifti::read(dir.path().join("closed.nii")).unwrap() == truth);
}
