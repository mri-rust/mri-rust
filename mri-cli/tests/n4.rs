use mri_nifti::{read, write};
use mri_process::{correct_bias, region_stats};
use std::process::Command;

#[test]
fn n4_uniform_and_two_tissue_phantoms() {
    let dir = tempfile::tempdir().unwrap();
    let file = |name: &str| dir.path().join(name);
    let run = |args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_mri-cli"))
            .current_dir(dir.path())
            .env("PATH", "")
            .args(args)
            .output()
            .unwrap();
        assert!(result.status.success(), "{args:?} {result:?}");
    };
    run(&["fake", "--shape", "40,40,40", "--biased", "-o", "raw.nii"]);
    run(&["threshold", "raw.nii", "mask.nii", "--cutoff", "1"]);
    run(&["bias-correct", "raw.nii", "fixed.nii", "--mask", "mask.nii"]);
    run(&["bias-correct", "raw.nii", "field.nii.gz", "--field-only"]);
    let mut raw = read(file("raw.nii")).unwrap();
    let mask = read(file("mask.nii")).unwrap();
    let fixed = read(file("fixed.nii")).unwrap();
    let gain = read(file("field.nii.gz")).unwrap();
    assert!(correct_bias(&raw, &gain).unwrap() == fixed);
    let cv = |v| {
        let stats = region_stats(v, Some(&mask)).unwrap();
        stats.std_dev / stats.mean
    };
    eprintln!("foreground CV {} -> {}", cv(&raw), cv(&fixed));
    assert!(cv(&fixed) < cv(&raw) / 2.);
    let (_, truth) = mri_fake::biased_phantom([40; 3]).unwrap();
    let ratio = correct_bias(&gain, &truth).unwrap();
    assert!(cv(&ratio) < 0.02);
    assert!(gain.voxels().iter().all(|v| v.is_finite() && *v > 0.));
    assert!(
        fixed
            .voxels()
            .iter()
            .zip(mask.voxels())
            .all(|(&v, &m)| m == 1. || v == 0.)
    );
    let mut inner = mask.clone();
    let mut outer = mask.clone();
    for (i, v) in raw.voxels_mut().iter_mut().enumerate() {
        let r2 = [i % 40, i / 40 % 40, i / 1600]
            .map(|x| (x as f64 - 19.5).powi(2))
            .iter()
            .sum::<f64>();
        if r2 < 81. {
            *v *= 1.6;
            outer.voxels_mut()[i] = 0.;
        } else {
            inner.voxels_mut()[i] = 0.;
        }
    }
    raw.geometry.affine[2][2] = 2.5;
    raw.geometry.spacing[2] = 2.5;
    inner.geometry = raw.geometry.clone();
    outer.geometry = raw.geometry.clone();
    write(file("two.nii"), &raw).unwrap();
    run(&["bias-correct", "two.nii", "two-gain.nii", "--field-only"]);
    let restored = correct_bias(&raw, &read(file("two-gain.nii")).unwrap()).unwrap();
    let mean = |m| region_stats(&restored, Some(m)).unwrap().mean;
    let contrast = mean(&inner) / mean(&outer);
    eprintln!("two-tissue contrast {contrast}");
    assert!((contrast - 1.6).abs() < 0.08);
}
