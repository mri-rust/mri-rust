use mri_core::{Series, Volume};
use std::{
    path::Path,
    process::{Command, Stdio},
};

fn preview(dir: &Path, args: &[&str], status: i32) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_mri-cli"))
        .current_dir(dir)
        .arg("preview")
        .args(args)
        .env("COLUMNS", "1")
        .env("LINES", "1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(status), "{args:?} {out:?}");
    assert_eq!(out.stderr.is_empty(), status == 0);
    assert_eq!(out.stdout.is_empty(), status != 0);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.bytes().all(|byte| b" .:-=+*#%@X\n".contains(&byte)));
    text
}

#[test]
fn redirected_output_is_predictable_and_uses_mask_and_window() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let v = Volume::new([2, 2, 1], vec![-1., 1., 0., 2.]).unwrap();
    mri_nifti::write(dir.join("private.nii.gz"), &v).unwrap();
    let mask = Volume::new([2, 2, 1], vec![0., 1., 0., 0.]).unwrap();
    mri_nifti::write(dir.join("mask.nii"), &mask).unwrap();
    let text = preview(dir, &["private.nii.gz"], 0);
    assert_eq!(text.lines().count(), 40);
    assert!(text.lines().all(|line| line.len() == 80));
    let args = [
        "private.nii.gz",
        "--window",
        "-1",
        "1",
        "--width",
        "4",
        "--mask",
        "mask.nii",
    ];
    assert_eq!(preview(dir, &args, 0), "++@@\n  XX\n");
    assert_eq!(
        preview(dir, &[&args[..], &["--plane", "k"]].concat(), 0),
        "  XX\n++@@\n"
    );
    assert_eq!(
        preview(dir, &["private.nii.gz", "--width", "1", "--height", "1"], 0),
        "+\n"
    );
    for args in [["--width", "0"], ["--height", "257"], ["--width", "513"]] {
        preview(dir, &["private.nii.gz", args[0], args[1]], 2);
    }
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), 2);
}

#[test]
fn montage_requires_a_valid_frame_and_room_for_each_tile() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let series = Series::new([2, 1, 2, 2], vec![1., 1., 0., 0., 0., 0., 1., 1.]).unwrap();
    mri_nifti::write_series(dir.join("v.nii"), &series).unwrap();
    let args = ["v.nii", "--grid", "2", "1", "--width", "4"];
    preview(dir, &args, 1);
    for (frame, expected) in [("0", "@@  \n"), ("1", "  @@\n")] {
        assert_eq!(
            preview(dir, &[&args[..], &["--frame", frame]].concat(), 0),
            expected
        );
    }
    preview(
        dir,
        &["v.nii", "--frame", "0", "--grid", "2", "1", "--width", "1"],
        1,
    );
    preview(
        dir,
        &["v.nii", "--frame", "0", "--grid", "2", "1", "--slice", "0"],
        2,
    );
    preview(dir, &["v.nii", "--frame", "2"], 1);
}

#[test]
fn a_reader_that_stops_early_does_not_produce_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let image = Volume::new([2, 2, 1], vec![0.; 4]).unwrap();
    mri_nifti::write(dir.path().join("v.nii"), &image).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_mri-cli"))
        .current_dir(dir.path())
        .args(["preview", "v.nii", "--width", "512", "--height", "256"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert!(out.stderr.is_empty());
}
