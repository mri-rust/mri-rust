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
