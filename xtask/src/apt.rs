//! Signed flat repository. The test path always uses an ephemeral keyring.
use super::{Result, VERSION, digest, run};
use flate2::{Compression, write::GzEncoder};
use std::{
    env,
    fs::{self, File},
    io::Write,
    path::Path,
    process::Command,
};

pub(super) fn repository(target: &Path, name: &str, key: &str, home: Option<&Path>) -> Result {
    if key.trim().is_empty() {
        return Err("missing GPG_KEY_ID".into());
    }
    let dir = target.join(name);
    fs::create_dir_all(&dir)?;
    for arch in ["amd64", "arm64"] {
        let package = format!("mri_{VERSION}_{arch}.deb");
        fs::copy(target.join("dist").join(&package), dir.join(&package))?;
    }
    run(Command::new("dpkg-scanpackages")
        .current_dir(&dir)
        .args(["--multiversion", ".", "/dev/null"])
        .stdout(File::create(dir.join("Packages"))?))?;
    let mut gzip = GzEncoder::new(File::create(dir.join("Packages.gz"))?, Compression::best());
    gzip.write_all(&fs::read(dir.join("Packages"))?)?;
    gzip.finish()?;
    let date = Command::new("date")
        .env("LC_ALL", "C")
        .args(["-u", "+%a, %d %b %Y %H:%M:%S UTC"])
        .output()?;
    if !date.status.success() {
        return Err("could not determine Release date".into());
    }
    let mut release = File::create(dir.join("Release"))?;
    writeln!(
        release,
        "Origin: MRI Rust\nLabel: MRI Rust\nArchitectures: amd64 arm64\nDate: {}\nSHA256:",
        String::from_utf8(date.stdout)?.trim()
    )?;
    for name in ["Packages", "Packages.gz"] {
        let path = dir.join(name);
        writeln!(
            release,
            " {} {:16} {name}",
            digest(&path)?,
            fs::metadata(path)?.len()
        )?;
    }
    drop(release);
    let gpg = || {
        let mut cmd = Command::new("gpg");
        cmd.current_dir(&dir).args(["--batch", "--yes"]);
        if let Some(home) = home {
            cmd.env("GNUPGHOME", home);
        }
        cmd
    };
    run(gpg().args([
        "--local-user",
        key,
        "--armor",
        "--detach-sign",
        "-o",
        "Release.gpg",
        "Release",
    ]))?;
    run(gpg().args([
        "--local-user",
        key,
        "--clearsign",
        "-o",
        "InRelease",
        "Release",
    ]))?;
    run(gpg()
        .args(["--armor", "--export", key])
        .stdout(File::create(dir.join("mri.asc"))?))?;
    if fs::metadata(dir.join("mri.asc"))?.len() == 0 {
        return Err("empty public key".into());
    }
    run(gpg().args(["--verify", "InRelease"]))
}

pub(super) fn test(target: &Path) -> Result {
    let home = tempfile::Builder::new()
        .prefix("mri-test")
        .tempdir_in("/tmp")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(home.path(), fs::Permissions::from_mode(0o700))?;
    }
    let key = "test@example.invalid";
    run(Command::new("gpg").env("GNUPGHOME", home.path()).args([
        "--batch",
        "--pinentry-mode",
        "loopback",
        "--passphrase",
        "",
        "--quick-generate-key",
        "MRI packaging test <test@example.invalid>",
        "rsa3072",
        "sign",
        "1d",
    ]))?;
    let result = repository(target, "apt-test", key, Some(home.path()));
    let _ = Command::new("gpgconf")
        .env("GNUPGHOME", home.path())
        .args(["--kill", "gpg-agent"])
        .status();
    result?;
    let dir = target.join("apt-test").canonicalize()?;
    fs::write(
        dir.join("mri.list"),
        "deb [signed-by=/repo/mri.asc] file:/repo ./\n",
    )?;
    let image = env::var("DEBIAN_IMAGE")
        .unwrap_or_else(|_| "docker.io/library/debian:bookworm-slim".into());
    let container = Command::new("podman")
        .args(["run", "--rm", "--detach", "--network=none", "--volume"])
        .arg(format!("{}:/repo:ro", dir.display()))
        .args([&image, "sleep", "300"])
        .output()?;
    if !container.status.success() {
        return Err(String::from_utf8_lossy(&container.stderr)
            .into_owned()
            .into());
    }
    let id = String::from_utf8(container.stdout)?;
    let id = id.trim();
    let exec = || {
        let mut cmd = Command::new("podman");
        cmd.args(["exec", "--workdir", "/tmp", id]);
        cmd
    };
    let check = || -> Result {
        for args in [&["update"][..], &["install", "-y", "mri"]] {
            run(exec()
                .args([
                    "apt-get",
                    "-o",
                    "Dir::Etc::sourcelist=/repo/mri.list",
                    "-o",
                    "Dir::Etc::sourceparts=-",
                ])
                .args(args))?;
        }
        run(exec().args(["mri", "fake", "--shape", "4,5,6"]))?;
        let output = exec().args(["mri", "info", "phantom.nii.gz"]).output()?;
        if !output.status.success() || !String::from_utf8(output.stdout)?.contains("4 × 5 × 6") {
            return Err("APT smoke test failed".into());
        }
        Ok(())
    };
    let result = check();
    run(Command::new("podman").args(["stop", "--time", "1", id]))?;
    result
}
