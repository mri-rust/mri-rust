use mri_core::{Series, Volume};
use mri_nifti::{write, write_series};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn compare(dir: &Path, args: &[&str], stdin: &str, code: i32) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_mri-cli"))
        .current_dir(dir)
        .args([
            "flair",
            "compare",
            "--t1-ms",
            "4000",
            "--t2-ms",
            "2000",
            "--inversion-factor",
            "0.8",
        ])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(code), "{args:?} {out:?}");
    assert_eq!(out.stderr.is_empty(), code == 0);
    assert!(!String::from_utf8_lossy(&out.stdout).contains("secret"));
    if code == 0 {
        assert_eq!(out.stdout.iter().filter(|&&c| c == b'\n').count(), 1);
        serde_json::from_slice(&out.stdout).unwrap()
    } else {
        assert!(out.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&out.stderr).contains("secret"));
        Value::Null
    }
}

#[test]
fn table_stdin_and_mixed_files_agree_in_frame_order() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let data = "500\t480\n1000\t302\n2000\t7\n2000\t9\n";
    fs::write(d.join("secret.tsv"), data).unwrap();
    let mut expected = compare(
        d,
        &["--table", "secret.tsv", "--hold-out-ms", "2000"],
        "",
        0,
    );
    assert_eq!(
        expected,
        compare(d, &["--table", "-", "--hold-out-ms", "2000"], data, 0)
    );
    assert_eq!(expected["mask_voxels"], Value::Null);
    assert_eq!(expected["calibration"]["count"], 2);
    assert_eq!(expected["held_out"]["count"], 2);
    assert_eq!(expected["samples"][3]["observed"], 9.);
    assert_eq!(
        expected["samples"][2]["predicted"],
        expected["samples"][3]["predicted"]
    );
    assert_eq!(expected["model"], "partial_ir_magnitude");
    let vol = |values| Volume::new([3, 1, 1], values).unwrap();
    write(d.join("mask.nii"), &vol(vec![1., 0., 1.])).unwrap();
    write(d.join("secret.nii"), &vol(vec![479., -5., 481.])).unwrap();
    let mut series = Series::new(
        [3, 1, 1, 3],
        vec![302., 99., 302., 4., 99., 10., 9., 99., 9.],
    )
    .unwrap();
    series.timing.step = 3.;
    write_series(d.join("series.nii.gz"), &series).unwrap();
    let args = [
        "secret.nii",
        "series.nii.gz",
        "--mask",
        "mask.nii",
        "--ti-ms",
        "500,1000,2000,2000",
        "--hold-out-ms",
        "2000",
    ];
    expected["mask_voxels"] = json!(2);
    assert_eq!(compare(d, &args, "", 0), expected);
    let mut cv = compare(d, &["--table", "-", "--leave-one-ti-out"], data, 0);
    assert_eq!(cv["method"], "leave_one_ti_out");
    assert_eq!(cv["held_out"]["count"], 4);
    assert_eq!(cv["folds"].as_array().unwrap().len(), 3);
    assert_eq!(cv["folds"][2]["ti_ms"], 2000.);
    assert_eq!(cv["folds"][2]["held_out"], expected["held_out"]);
    assert_eq!(cv["folds"][2]["scale"], expected["scale"]);
    assert!(cv.get("scale").is_none() && cv.get("calibration").is_none());
    cv["mask_voxels"] = json!(2);
    let auto = [&args[..6], &["--leave-one-ti-out"]].concat();
    assert_eq!(compare(d, &auto, "", 0), cv);
    let mut bytes = fs::read(d.join("series.nii.gz")).unwrap();
    let crc = bytes.len() - 8;
    bytes[crc] ^= 1;
    fs::write(d.join("series.nii.gz"), bytes).unwrap();
    compare(d, &args, "", 1);
    compare(d, &auto, "", 1);
}

#[test]
fn rejects_invalid_grids_masks_magnitudes_and_frame_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    let vol = |a, b| Volume::new([2, 1, 1], vec![a, b]).unwrap();
    let mut shifted = vol(1., 1.);
    shifted.geometry.affine[0][3] = 5.;
    for (name, v) in [
        ("ok.nii", vol(1., 1.)),
        ("bad.nii", vol(1., 0.3)),
        ("empty.nii", vol(0., 0.)),
        ("shift.nii", shifted),
        ("negative.nii", vol(-1., 10.)),
        ("nan.nii", vol(f32::NAN, 1.)),
    ] {
        write(d.join(name), &v).unwrap();
    }
    let run = |file: &str, mask: &str, times: &str| {
        compare(
            d,
            &[
                "ok.nii",
                file,
                "--mask",
                mask,
                "--ti-ms",
                times,
                "--hold-out-ms",
                "500",
            ],
            "",
            1,
        )
    };
    for mask in ["empty.nii", "bad.nii", "shift.nii"] {
        run("ok.nii", mask, "500,1000");
    }
    for image in ["negative.nii", "nan.nii", "shift.nii"] {
        run(image, "ok.nii", "500,1000");
    }
    for times in ["500", "500,1000,1500", "500,9000"] {
        run("ok.nii", "ok.nii", times);
    }
}

#[test]
fn exclusive_input_modes_and_private_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    for args in [
        &["--table", "-", "--mask", "mask.nii"][..],
        &["--table", "-", "--ti-ms", "500,1500"],
        &["--table", "-", "scan.nii"],
        &["scan.nii", "--ti-ms", "500,1500"],
        &["scan.nii", "--mask", "mask.nii"],
        &[],
    ] {
        compare(d, &[args, &["--hold-out-ms", "500"]].concat(), "", 2);
    }
    compare(d, &["--table", "-"], "", 2);
    compare(
        d,
        &["--table", "-", "--hold-out-ms", "500", "--leave-one-ti-out"],
        "",
        2,
    );
    for data in ["500 1\n500 2", "500 0\n1000 9", "500 1\nsecret 5"] {
        compare(d, &["--table", "-", "--leave-one-ti-out"], data, 1);
    }
    compare(
        d,
        &["--table", "-", "--hold-out-ms", "500"],
        "500 7\nsecret 99\n",
        1,
    );
    fs::write(d.join("large.tsv"), vec![b' '; 256 * 1024 + 1]).unwrap();
    compare(d, &["--table", "large.tsv", "--hold-out-ms", "500"], "", 1);
}
