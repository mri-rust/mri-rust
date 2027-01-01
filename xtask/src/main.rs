//! Release artifacts and verification. Run from the workspace root with cargo xtask.
mod apt;
mod workspace;
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use sha2::{Digest, Sha256};
use std::{
    env,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    process::Command,
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const NOTICES: [(&str, &str); 2] = [
    ("ITK-LICENSE.txt", "packaging/itk/LICENSE.txt"),
    ("ITK-NOTICE.txt", "packaging/itk/NOTICE.txt"),
];
const TARGETS: [(&str, &str); 5] = [
    ("mac_arm", "aarch64-apple-darwin"),
    ("mac_intel", "x86_64-apple-darwin"),
    ("linux_arm", "aarch64-unknown-linux-musl"),
    ("linux_intel", "x86_64-unknown-linux-musl"),
    ("windows", "x86_64-pc-windows-gnu"),
];

fn base() -> String {
    format!("https://github.com/mri-rust/mri-rust/releases/download/mri-v{VERSION}")
}
fn archive(target: &str) -> String {
    let suffix = if target.contains("windows") {
        "zip"
    } else {
        "tar.gz"
    };
    format!("mri-{VERSION}-{target}.{suffix}")
}
fn digest(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    std::io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}
fn template(name: &str) -> Result<String> {
    Ok(fs::read_to_string(Path::new("packaging").join(name))?
        .replace("$version", VERSION)
        .replace("$base", &base()))
}
fn run(cmd: &mut Command) -> Result {
    if !cmd.status()?.success() {
        return Err(format!("failed: {cmd:?}").into());
    }
    Ok(())
}

fn deb(out: &Path, exe: &Path, arch: &str) -> Result {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    #[cfg(unix)]
    fs::set_permissions(root, fs::Permissions::from_mode(0o755))?;
    for dir in ["DEBIAN", "usr/bin", "usr/share/doc/mri"] {
        fs::create_dir_all(root.join(dir))?;
    }
    fs::write(
        root.join("DEBIAN/control"),
        template("apt/control.in")?.replace("$arch", arch),
    )?;
    fs::copy(exe, root.join("usr/bin/mri"))?;
    fs::copy("LICENSE.md", root.join("usr/share/doc/mri/copyright"))?;
    for (name, source) in NOTICES {
        fs::copy(source, root.join("usr/share/doc/mri").join(name))?;
    }
    run(Command::new("dpkg-deb")
        .args(["--root-owner-group", "--build"])
        .arg(root)
        .arg(out.join(format!("mri_{VERSION}_{arch}.deb"))))
}

fn package(target_dir: &Path, out: &Path, key: &str) -> Result {
    let (_, target) = TARGETS
        .into_iter()
        .find(|(name, _)| *name == key)
        .ok_or("unknown platform")?;
    let name = archive(target);
    let release = target_dir.join(target).join("release");
    if key == "windows" {
        let exe = release.join("mri.exe");
        let mut bundle = ZipWriter::new(File::create(out.join(&name))?);
        for (name, path) in [
            ("mri.exe", exe.as_path()),
            ("LICENSE.md", Path::new("LICENSE.md")),
        ]
        .into_iter()
        .chain(NOTICES.map(|(name, source)| (name, Path::new(source))))
        {
            bundle.start_file(name, SimpleFileOptions::default())?;
            std::io::copy(&mut File::open(path)?, &mut bundle)?;
        }
        bundle.finish()?;
        let choco = target_dir.join("chocolatey");
        let tools = choco.join("tools");
        fs::create_dir_all(&tools)?;
        fs::copy(&exe, tools.join("mri.exe"))?;
        fs::copy("LICENSE.md", tools.join("LICENSE.txt"))?;
        for (name, source) in NOTICES {
            fs::copy(source, tools.join(name))?;
        }
        fs::write(
            choco.join("mri.nuspec"),
            template("chocolatey/mri.nuspec.in")?,
        )?;
        fs::write(
            tools.join("VERIFICATION.txt"),
            format!(
                "Download the official Windows x64 archive from {}/{name}\nVerify the archive SHA-256 against {}/SHA256SUMS.\nExtract mri.exe and run Get-FileHash .\\mri.exe -Algorithm SHA256 on both the extracted and packaged executables.\nExpected SHA-256 for mri.exe: {}\n",
                base(),
                base(),
                digest(&exe)?
            ),
        )?;
    } else {
        let exe = release.join("mri");
        let gzip = GzEncoder::new(File::create(out.join(name))?, Compression::default());
        let mut tar = tar::Builder::new(gzip);
        // Linkers can leave holes in an ELF executable. A GNU sparse
        // entry is not portable to all package-manager tar readers.
        tar.sparse(false);
        tar.append_path_with_name(&exe, "mri")?;
        tar.append_path("LICENSE.md")?;
        for (name, source) in NOTICES {
            tar.append_path_with_name(source, name)?;
        }
        tar.into_inner()?.finish()?;
        if key.starts_with("linux") {
            deb(
                out,
                &exe,
                if key == "linux_arm" { "arm64" } else { "amd64" },
            )?;
        }
    }
    Ok(())
}

fn artifacts() -> Vec<String> {
    let mut files = TARGETS.map(|(_, target)| archive(target)).to_vec();
    files.extend([
        "mri.json".into(),
        "mri.rb".into(),
        format!("mri.{VERSION}.nupkg"),
        format!("mri_{VERSION}_arm64.deb"),
        format!("mri_{VERSION}_amd64.deb"),
    ]);
    files.sort();
    files
}

fn sums(out: &Path) -> Result<String> {
    let mut text = String::new();
    for name in artifacts() {
        text.push_str(&format!("{}  {name}\n", digest(&out.join(&name))?));
    }
    Ok(text)
}

fn manifests(out: &Path) -> Result {
    for (source, dest) in [
        ("homebrew/mri.rb.in", "mri.rb"),
        ("scoop/mri.json.in", "mri.json"),
    ] {
        let mut body = template(source)?;
        for (key, target) in TARGETS {
            let name = archive(target);
            body = body
                .replace(&format!("${key}_hash"), &digest(&out.join(&name))?)
                .replace(&format!("${key}"), &name);
        }
        fs::write(out.join(dest), body)?;
    }
    fs::write(out.join("SHA256SUMS"), sums(out)?)?;
    Ok(())
}

fn zip_entry(path: &Path, name: &str) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    ZipArchive::new(File::open(path)?)?
        .by_name(name)?
        .read_to_end(&mut data)?;
    Ok(data)
}

fn verify(out: &Path) -> Result {
    if fs::read_to_string(out.join("SHA256SUMS"))? != sums(out)? {
        return Err("invalid SHA256SUMS".into());
    }
    let formula = fs::read_to_string(out.join("mri.rb"))?.replace("\r\n", "\n");
    run(Command::new("ruby").arg("-c").arg(out.join("mri.rb")))?;
    for (key, target) in TARGETS {
        let name = archive(target);
        let file = out.join(&name);
        let hash = digest(&file)?;
        let url = format!("{}/{name}", base());
        if key == "windows" {
            let scoop: serde_json::Value =
                serde_json::from_reader(File::open(out.join("mri.json"))?)?;
            let windows = &scoop["architecture"]["64bit"];
            if scoop["version"] != VERSION
                || windows["url"] != url
                || windows["hash"] != hash
                || scoop["bin"] != "mri.exe"
            {
                return Err("incorrect Scoop manifest".into());
            }
            let exe = zip_entry(&file, "mri.exe")?;
            if !exe.starts_with(b"MZ")
                || zip_entry(&out.join(format!("mri.{VERSION}.nupkg")), "tools/mri.exe")? != exe
            {
                return Err("Windows binaries differ".into());
            }
        } else {
            if !formula.contains(&format!("url \"{url}\"\n      sha256 \"{hash}\"")) {
                return Err(format!("incorrect formula for {target}").into());
            }
            let mut bundle = tar::Archive::new(GzDecoder::new(File::open(file)?));
            let (mut binary, mut license) = (false, false);
            for item in bundle.entries()? {
                let entry = item?;
                if entry.header().entry_type().is_file() {
                    binary |= entry.path()?.as_ref() == Path::new("mri")
                        && entry.header().mode()? & 0o111 != 0;
                    license |= entry.path()?.as_ref() == Path::new("LICENSE.md");
                }
            }
            if !(binary && license) {
                return Err(format!("invalid contents of {name}").into());
            }
        }
    }
    for arch in ["amd64", "arm64"] {
        for (field, expected) in [
            ("Package", "mri"),
            ("Architecture", arch),
            ("Version", VERSION),
        ] {
            let check = Command::new("dpkg-deb")
                .arg("-f")
                .arg(out.join(format!("mri_{VERSION}_{arch}.deb")))
                .arg(field)
                .output()?;
            if !check.status.success() || String::from_utf8(check.stdout)?.trim() != expected {
                return Err(format!("invalid {arch} package {field}").into());
            }
        }
    }
    Ok(())
}

fn winget(target: &Path, out: &Path) -> Result {
    let name = archive("x86_64-pc-windows-gnu");
    let hash = digest(&out.join(&name))?;
    let expected = format!("{hash}  {name}");
    if !fs::read_to_string(out.join("SHA256SUMS"))?
        .lines()
        .any(|line| line == expected)
    {
        return Err("Windows ZIP does not match release SHA256SUMS".into());
    }
    if !zip_entry(&out.join(&name), "mri.exe")?.starts_with(b"MZ") {
        return Err("missing Windows executable".into());
    }
    let dir = target
        .join("winget")
        .join("manifests/m/mri-rust/mri")
        .join(VERSION);
    fs::create_dir_all(&dir)?;
    for suffix in ["", ".installer", ".locale.en-US"] {
        let file = format!("mri-rust.mri{suffix}.yaml");
        let text = template(&format!("winget/{file}.in"))?
            .replace("$windows", &name)
            .replace("$hash", &hash.to_ascii_uppercase());
        fs::write(dir.join(file), text.replace("\r\n", "\n"))?;
    }
    println!("{}", dir.display());
    Ok(())
}

fn main() -> Result {
    let target = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| "target".into());
    let out = target.join("dist");
    fs::create_dir_all(&out)?;
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [cmd] if cmd=="ci"=>workspace::ci(),
        [cmd] if cmd=="viewer"=>workspace::viewer(&target),
        [cmd] if cmd=="publish-pages"=>workspace::publish_pages(),
        [cmd] if cmd=="apt-repo"=>apt::repository(&target,&env::var("APT_DIR").unwrap_or_else(|_|"apt".into()),&env::var("GPG_KEY_ID")?,None),
        [cmd] if cmd=="test-apt"=>apt::test(&target),
        [cmd, key] if cmd == "package" => package(&target, &out, key),
        [cmd] if cmd == "manifests" => manifests(&out),
        [cmd] if cmd == "verify" => verify(&out),
        [cmd] if cmd == "winget" => winget(&target, &out),
        _ => Err("usage: cargo xtask ci | viewer | package KEY | manifests | verify | winget | apt-repo | test-apt | publish-pages".into()),
    }
}
