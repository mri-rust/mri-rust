# Install MRI Rust

## From crates.io

Install [mri](https://crates.io/crates/mri) with Rust 1.99 or newer.

```sh
cargo install mri
mri --version
mri fake --help
```

## Directly from GitHub

To build the current main branch, run

```sh
cargo install --locked --git https://github.com/mri-rust/mri-rust.git mri
mri fake --help
```

## From the checkout

Use Rust 1.99 or newer. Cargo fetches the Rust `itk` and `itk-core`
crates from crates.io. Run in the directory containing the MRI
workspace Cargo.toml.

```sh
cargo install --locked --path mri
mri --version
mri fake --help
```

To run without installing, use `cargo run -p mri -- fake --help`.
The standalone CLI crate can also be installed with
`cargo install --locked --path mri-cli`, which supplies the `mri-cli` executable.

## Package channels

Cargo, Homebrew and Chocolatey are available now. On Windows x64,
`choco install mri` installs the latest approved release. Check the
[Chocolatey version history](https://community.chocolatey.org/packages/mri#versionhistory)
for updates awaiting review. For direct downloads see the
[GitHub releases](https://github.com/mri-rust/mri-rust/releases).

| Channel | One-time setup or prerequisite | Install |
| --- | --- | --- |
| Cargo | Rust 1.99 or newer | `cargo install mri` |
| WinGet | Windows x64, once [Microsoft publishes the package](https://github.com/microsoft/winget-pkgs/pull/524769) | `winget install --id mri-rust.mri --exact` |
| Homebrew | [Public MRI tap](https://github.com/mri-rust/homebrew-tap) | `brew install mri-rust/tap/mri` |
| Chocolatey | Windows x64, [Chocolatey Community Repository](https://community.chocolatey.org/packages/mri) or the local feed below | `choco install mri` |
| Scoop | `scoop bucket add mri-rust https://github.com/mri-rust/scoop-bucket` | `scoop install mri` |
| Debian and Ubuntu | Download the [amd64 or arm64 package](https://github.com/mri-rust/mri-rust/releases/tag/mri-v0.3.0) | `sudo apt install ./mri_0.3.0_amd64.deb` or the arm64 equivalent |

The project's binaries target Intel and Apple Silicon Macs, amd64 and arm64 Linux,
and x64 Windows. See [packaging](packaging/README.md) to build these files.

### Homebrew

Use the fully qualified name to add the public tap and install MRI.
No GitHub login is required.

```sh
brew install mri-rust/tap/mri
mri --version
brew test mri
```

For the short package name, review the [formula](https://github.com/mri-rust/homebrew-tap/blob/main/Formula/mri.rb)
and trust just that formula. Skip the trust step on older versions of
Homebrew that lack the command.

```sh
brew tap mri-rust/tap
brew trust --formula mri-rust/tap/mri
brew install mri
```

To upgrade an existing install, run

```sh
brew update
brew upgrade mri-rust/tap/mri
mri --version
```

From version 0.2.1, `mri fake` displays help and creates no file. Run
`mri fake -o phantom.nii.gz` to generate a phantom with the default settings.
Use the GitHub build above for commands under development.

### Local Windows package

In an elevated PowerShell session, use the local directory containing the
generated `.nupkg` as a Chocolatey feed.

```powershell
choco source add --name=mri-local --source="$((Resolve-Path target/dist).Path)"
choco install mri --source=mri-local
```

### Debian and Ubuntu

For a single downloaded package, verify its checksum and use
`sudo apt install ./mri_0.3.0_amd64.deb` or `sudo apt install ./mri_0.3.0_arm64.deb`.

The project currently distributes standalone packages. For updates from
a signed APT mirror, first obtain the repository URL and signing key
fingerprint from the maintainer through a trusted channel. Set `MRI_APT_URL`
to the repository URL without a trailing slash. Verify the displayed
fingerprint before installing the key.

```sh
curl -fsSLo mri.asc "$MRI_APT_URL/mri.asc"
gpg --show-keys --fingerprint mri.asc
```

Once verified, scope the key to this repository.

```sh
sudo install -Dm644 mri.asc /etc/apt/keyrings/mri.asc
echo "deb [signed-by=/etc/apt/keyrings/mri.asc] $MRI_APT_URL ./" |
  sudo tee /etc/apt/sources.list.d/mri.list
sudo apt update
sudo apt install mri
```

## N4 bias correction

Version 0.2.0 runs N4 in process using Rust. The CLI includes
the estimator and requires no additional interpreter or image libraries.

```sh
mri bias-correct input.nii corrected.nii --mask mask.nii
mri bias-correct input.nii gain.nii --mask mask.nii --field-only
```
