use super::{Result, run};
use std::process::Command;

pub(super) fn ci() -> Result {
    let cargo = |args: &[&str]| run(Command::new("cargo").args(args));
    cargo(&["fmt", "--all", "--check"])?;
    cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
        "--",
        "-D",
        "warnings",
    ])?;
    cargo(&["test", "--workspace", "--locked"])?;
    run(Command::new("cargo")
        .env("RUSTDOCFLAGS", "-D warnings")
        .args(["doc", "--workspace", "--no-deps", "--locked"]))?;
    let check = ["check", "--locked", "-p", "mri", "--no-default-features"];
    cargo(&check)?;
    for feature in ["fake", "process", "nifti", "render", "flair", "cli"] {
        run(Command::new("cargo")
            .args(check)
            .args(["--features", feature]))?;
    }
    cargo(&["run", "-p", "mri", "--locked", "--", "fake", "--help"])
}

/// Regenerate the in-memory viewer decoder with a 256 MiB linear memory limit.
pub(super) fn viewer(target: &std::path::Path) -> Result {
    run(Command::new("cargo").args([
        "rustc",
        "--release",
        "--locked",
        "-p",
        "mri-render",
        "--example",
        "local",
        "--target",
        "wasm32-wasip1",
        "--",
        "-C",
        "link-arg=--max-memory=268435456",
        "-C",
        "strip=symbols",
    ]))?;
    let wasm = std::fs::read(target.join("wasm32-wasip1/release/examples/local.wasm"))?;
    std::fs::write("mri-rust.github.io/static/local.wasm", wasm)?;
    Ok(())
}

fn git(args: &[&str]) -> Result<String> {
    let out = Command::new("git").args(args).output()?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned().into());
    }
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

/// Publish the committed site tree to a clean, temporary checkout.
pub(super) fn publish_pages() -> Result {
    let site = "mri-rust.github.io";
    if !git(&["status", "--porcelain", "--", site])?.is_empty() {
        return Err("commit the site changes before publishing".into());
    }
    let rev = git(&["rev-parse", "--short", "HEAD"])?;
    let tmp = tempfile::tempdir()?;
    let repo = tmp.path().join("repo");
    run(Command::new("git")
        .args([
            "clone",
            "--depth",
            "1",
            "git@github.com:mri-rust/mri-rust.github.io.git",
        ])
        .arg(&repo))?;
    let checkout = |args: &[&str]| run(Command::new("git").current_dir(&repo).args(args));
    checkout(&["rm", "-qr", "--ignore-unmatch", "."])?;
    let archive = tmp.path().join("site.tar");
    run(Command::new("git")
        .args(["archive", "-o"])
        .arg(&archive)
        .arg(format!("{rev}:{site}")))?;
    tar::Archive::new(std::fs::File::open(archive)?).unpack(&repo)?;
    checkout(&["add", "-A"])?;
    let diff = Command::new("git")
        .current_dir(&repo)
        .args(["diff", "--cached", "--quiet"])
        .status()?;
    match diff.code() {
        Some(0) => return Ok(()),
        Some(1) => {}
        _ => return Err("could not check staged site changes".into()),
    }
    checkout(&[
        "commit",
        "-m",
        &format!("Publish MRI documentation from {rev}"),
    ])?;
    checkout(&["push", "origin", "HEAD:main"])
}
