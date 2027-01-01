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

Use Rust 1.99 or newer. Run in the directory containing the workspace Cargo.toml.

```sh
cargo install --locked --path mri
mri --version
mri fake --help
```

To run without installing, use `cargo run -p mri -- fake --help`.
The standalone CLI crate can also be installed with
`cargo install --locked --path mri-cli`, which supplies the `mri-cli` executable.

## Package channels

Cargo is available now. The other channels require a separate package
release and the repository or feed setup described below.

| Channel | One-time setup or prerequisite | Install |
| --- | --- | --- |
| Cargo | Rust 1.99 or newer | `cargo install mri` |
| Homebrew | After the formula is published, run `brew tap mri-rust/tap` | `brew install mri` |
| Chocolatey | Use a feed containing the approved package, or add the local feed below | `choco install mri` |
| Scoop | After the bucket is published, run `scoop bucket add mri-rust https://github.com/mri-rust/scoop-bucket` | `scoop install mri` |
| Debian and Ubuntu | Add a signed source as described below | `sudo apt install mri` |

The project's binaries target Intel and Apple Silicon Macs, amd64 and arm64 Linux,
and x64 Windows. See [packaging](packaging/README.md) to build these files.

### Local Windows package

In an elevated PowerShell session, use the local directory containing the
generated `.nupkg` as a Chocolatey feed.

```powershell
choco source add --name=mri-local --source="$((Resolve-Path target/dist).Path)"
choco install mri --source=mri-local
```

### Debian and Ubuntu

For a single downloaded package, verify its checksum and use
`sudo apt install ./mri_0.1.0_amd64.deb` or the arm64 equivalent.

For updates through APT, first obtain the repository URL and signing key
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

## Optional N4 backend

On the development branch, `mri bias-correct` runs a local Python
interpreter with SimpleITK and NumPy. All other commands run in Rust.
Use a virtual environment and pass its interpreter to `--python`, or
activate it and use the default `python3`. The command never installs
packages itself.

```sh
python3 -m venv .venv
.venv/bin/python -m pip install SimpleITK numpy
mri bias-correct input.nii corrected.nii --mask mask.nii --python .venv/bin/python
```

On Windows use `.venv\Scripts\python.exe` for both Python paths.
The backend runs in isolated mode, so packages installed only in the user
site directory may be invisible. Use a trusted interpreter. The CLI passes
voxel samples and a mask to the interpreter over local pipes.
