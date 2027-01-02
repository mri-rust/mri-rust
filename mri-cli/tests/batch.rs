use mri_core::{Series, Volume};
use mri_nifti::{write, write_series};
use serde_json::{Value, json};
use std::{fs, io::BufReader, path::Path, process::Command};

fn batch(dir: &Path, args: &[&str], status: i32) -> Vec<Value> {
    let out = Command::new(env!("CARGO_BIN_EXE_mri-cli"))
        .current_dir(dir)
        .arg("batch")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(status), "{args:?} {out:?}");
    assert_eq!(out.stderr.is_empty(), status == 0);
    let diagnostic = String::from_utf8(out.stderr).unwrap();
    assert!(!diagnostic.contains("secret"), "{diagnostic}");
    let text = String::from_utf8(out.stdout).unwrap();
    if !args.contains(&"--include-filenames") {
        assert!(!text.contains("secret"), "{text}");
    }
    assert!(!text.contains("header-text"));
    assert!(text.is_empty() || text.ends_with('\n'));
    text.lines()
        .enumerate()
        .map(|(i, line)| {
            let row: Value = serde_json::from_str(line).unwrap();
            assert_eq!(row["index"], i);
            row
        })
        .collect()
}

fn pixels(dir: &Path, width: usize, height: usize) -> Vec<u8> {
    let file = fs::File::open(dir.join("sheet.png")).unwrap();
    let mut reader = png::Decoder::new(BufReader::new(file)).read_info().unwrap();
    let mut bytes = vec![0; width * height];
    let frame = reader.next_frame(&mut bytes).unwrap();
    assert_eq!([frame.width, frame.height], [width as u32, height as u32]);
    assert_eq!(frame.color_type, png::ColorType::Grayscale);
    reader.finish().unwrap();
    assert!(reader.info().uncompressed_latin1_text.is_empty());
    assert!(reader.info().compressed_latin1_text.is_empty());
    assert!(reader.info().utf8_text.is_empty());
    bytes
}

#[test]
fn ordered_private_reports_keep_duplicates_and_continue_after_errors() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    for (subdir, value) in [("secret-a", 1.), ("secret-b", 9.)] {
        fs::create_dir(d.join(subdir)).unwrap();
        let file = d.join(subdir).join("secret.nii");
        write(
            &file,
            &Volume::new([2, 1, 1], vec![value, value + 2.]).unwrap(),
        )
        .unwrap();
        let mut bytes = fs::read(&file).unwrap();
        bytes[148..159].copy_from_slice(b"header-text");
        fs::write(&file, &bytes).unwrap();
        fs::write(d.join("short.nii"), &bytes[..348]).unwrap();
    }
    let args = [
        "secret-a/secret.nii",
        "secret-missing.nii",
        "short.nii",
        "secret-b/secret.nii",
        "secret-a/secret.nii",
    ];
    let rows = batch(d, &args, 1);
    assert_eq!(rows, batch(d, &args, 1));
    assert_eq!(rows.len(), args.len());
    assert_eq!(
        rows[0]["stats"],
        json!({"min":1.,"max":3.,"mean":2.,"count":2,"std_dev":1.})
    );
    assert_eq!(rows[1], json!({"index":1,"ok":false,"error":"not_found"}));
    assert_eq!(
        rows[2],
        json!({"index":2,"ok":false,"error":"invalid_image"})
    );
    assert_eq!(rows[3]["stats"]["mean"], 10.);
    assert_eq!(rows[4]["stats"], rows[0]["stats"]);
    let headers = batch(
        d,
        &[
            "--header-only",
            "short.nii",
            args[0],
            args[3],
            "--include-filenames",
        ],
        0,
    );
    assert!(
        headers
            .iter()
            .all(|row| row["ok"] == true && row.get("stats").is_none())
    );
    assert_eq!(headers[1]["filename"], "secret.nii");
    assert_eq!(headers[2]["filename"], "secret.nii");
}

#[test]
fn one_ras_point_and_scale_across_permuted_and_reflected_grids() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    // Marker at [4,2,3] on the ALS grid, RAS [4,0,0].
    let image = mri_fake::landmark_phantom([8, 8, 6], 42).unwrap();
    write(d.join("secret.nii.gz"), &image).unwrap();
    let mut other = Volume::new([3, 3, 1], vec![0., 0., 0., 150., 200., 0., 0., 125., 0.]).unwrap();
    other.geometry.affine = [[-1., 0., 0., 5.], [0., 1., 0., -1.], [0., 0., 1., 0.]];
    write(d.join("second.nii"), &other).unwrap();
    let args = [
        "secret.nii.gz",
        "second.nii",
        "--world-mm",
        "4",
        "0",
        "0",
        "--sheet",
        "sheet.png",
        "--window",
        "100",
        "200",
    ];
    let rows = batch(d, &args, 0);
    assert_eq!(rows[0]["voxel"], json!([4, 2, 3]));
    assert_eq!(rows[1]["voxel"], json!([1, 1, 0]));
    assert_eq!(rows[0]["orientation"], "ALS");
    assert_eq!(rows[1]["orientation"], "LAS");
    for r in rows {
        assert_eq!(r["world_mm"], json!([4., 0., 0.]));
        assert_eq!(r["signal"], json!([200.]));
    }
    let bytes = pixels(d, 518, 259);
    let centre = 129 * 518 + 129;
    assert_eq!(bytes[centre], 255);
    assert_eq!(bytes[centre + 259], 255);
    assert_eq!(bytes[centre + 259 + 1], 128); // screen right is R
    assert_eq!(bytes[centre + 259 - 518], 64); // screen up is A
    assert!(batch(d, &args, 1).is_empty());
    assert_eq!(pixels(d, 518, 259), bytes);
}

#[test]
fn check_all_frames_and_discard_tiles_after_late_failures() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let mut series = Series::new([2, 1, 1, 3], vec![1., 2., 3., 4., 5., 6.]).unwrap();
    series.geometry.affine[0][3] = -2.;
    write_series(d.join("series.nii.gz"), &series).unwrap();
    let mut damaged = fs::read(d.join("series.nii.gz")).unwrap();
    let crc = damaged.len() - 8;
    damaged[crc] ^= 1;
    fs::write(d.join("secret.nii.gz"), damaged).unwrap();
    let mut values = fs::read(d.join("series.nii.gz")).unwrap();
    values.push(0);
    fs::write(d.join("junk.nii.gz"), values).unwrap();
    let mut bad = Series::new([2, 1, 1, 3], vec![1., 2., 3., 4., 5., f32::NAN]).unwrap();
    bad.geometry = series.geometry.clone();
    write_series(d.join("nan.nii"), &bad).unwrap();
    let rows = batch(
        d,
        &[
            "secret.nii.gz",
            "nan.nii",
            "junk.nii.gz",
            "series.nii.gz",
            "--world-mm",
            "-1.5",
            "0",
            "0",
            "--sheet",
            "sheet.png",
            "--frame",
            "1",
            "--window",
            "0",
            "8",
        ],
        1,
    );
    assert_eq!(rows[0]["error"], "invalid_image");
    assert_eq!(rows[1]["error"], "nonfinite");
    assert_eq!(rows[2]["error"], "invalid_image");
    assert_eq!(rows[3]["sheet_frame"], 1);
    assert_eq!(rows[3]["signal"], json!([2., 4., 6.]));
    assert_eq!(rows[3]["stats"]["count"], 6);
    assert_eq!(rows[3]["stats"]["mean"], 3.5);
    assert!((rows[3]["stats"]["std_dev"].as_f64().unwrap() - (35_f64 / 12.).sqrt()).abs() < 1e-12);
    let bytes = pixels(d, 518, 518);
    let centre = 129 * 518 + 129;
    for offset in [0, 259, 259 * 518] {
        assert_eq!(bytes[centre + offset], 160);
        assert_eq!(bytes[centre + offset + 1], 16);
    }
    assert_eq!(bytes[centre + 259 * 519], 128);
}

#[test]
fn geometry_frame_and_option_failures_are_explicit() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let mut v = Volume::new([2, 1, 1], vec![0., 1.]).unwrap();
    write(d.join("ok.nii"), &v).unwrap();
    v.geometry.sform_code = 0;
    write(d.join("unknown.nii"), &v).unwrap();
    let rows = batch(
        d,
        &["ok.nii", "unknown.nii", "--world-mm", "2", "0", "0"],
        1,
    );
    assert_eq!(rows[0]["error"], "outside_image");
    assert_eq!(rows[1]["error"], "invalid_geometry");
    assert_eq!(batch(d, &["unknown.nii"], 0)[0]["orientation"], Value::Null);
    for args in [
        &["ok.nii", "--header-only", "--world-mm", "1", "0", "0"][..],
        &["ok.nii", "--sheet", "sheet.png"],
        &["ok.nii", "--frame", "0"],
        &["ok.nii", "--pixel-mm", "1"],
        &["ok.nii", "--window", "0", "100"],
    ] {
        assert!(batch(d, args, 2).is_empty());
    }
    for extra in [&["--pixel-mm", "0"][..], &["--window", "2", "2"]] {
        let mut args = vec![
            "ok.nii",
            "--world-mm",
            "1",
            "0",
            "0",
            "--sheet",
            "sheet.png",
        ];
        args.extend_from_slice(extra);
        assert!(batch(d, &args, 1).is_empty());
    }
    assert!(!d.join("sheet.png").exists());
    let row = batch(
        d,
        &[
            "ok.nii",
            "--world-mm",
            "1",
            "0",
            "0",
            "--sheet",
            "sheet.png",
            "--frame",
            "1",
        ],
        1,
    );
    assert_eq!(row[0]["error"], "frame_out_of_range");
}
