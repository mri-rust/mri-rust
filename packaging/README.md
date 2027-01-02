# Release packaging

The workspace version in Cargo.toml determines the tag, artifact names and
manifest URLs. Update the version and all sibling dependency constraints
together. Run `cargo xtask ci` before a binary release.

## Cargo

Run `cargo package --workspace --exclude xtask --locked` before publishing.
The Rust `itk` dependency is pinned to a crates.io release with its default
features disabled. Use Cargo workspace publishing for the eight public crates.
The wrapper includes a binary that delegates to the CLI library, so
`cargo install mri` installs a command named `mri`.

```sh
cargo publish --locked --workspace --exclude xtask --dry-run
cargo publish --locked --workspace --exclude xtask
```

## Binary releases

Dispatch the Packages workflow manually to obtain a test artifact. Pushing
a matching tag such as `mri-v0.3.0` builds the same packages and creates a
GitHub release. The workflow does not publish to other registries.

For local builds use the corresponding Rust toolchain and
linker for each target. Run `cargo build --release --locked -p mri --target TARGET`
and then `cargo xtask package KEY` on each builder. Linux packaging needs dpkg-deb.
Use musl-tools on native Linux or cargo-zigbuild for cross compilation.

| KEY | TARGET |
| --- | --- |
| mac_arm | aarch64-apple-darwin |
| mac_intel | x86_64-apple-darwin |
| linux_arm | aarch64-unknown-linux-musl |
| linux_intel | x86_64-unknown-linux-musl |
| windows | x86_64-pc-windows-gnu |

Run `choco pack target/chocolatey/mri.nuspec --output-directory target/dist`
on Windows. The package embeds mri.exe for automatic shimming. Alternatively,
`dotnet pack target/chocolatey/mri.nuspec --output target/dist` works with
.NET 11. Collect all outputs under a clean `target/dist/`, then run
`cargo xtask manifests`. This calculates actual SHA-256 digests and writes
the formula, Scoop manifest and SHA256SUMS. Never regenerate the archives
after producing the manifests for a release. Run `cargo xtask verify` with
Ruby and dpkg-deb available to check the entire distribution.

## Distribution after a release

- Run the **Test WinGet release** workflow on the release revision. It checks
  the Windows archive against SHA256SUMS, generates the three manifests with
  `cargo xtask winget`, then validates, installs, exercises and removes the
  portable command on Windows. Submit the tested `winget` artifact to
  `microsoft/winget-pkgs` under `manifests/m/mri-rust/mri/VERSION/`.
- Verify the release's `mri.rb` against `SHA256SUMS` and compare the
  four platform digests before copying it to `Formula/mri.rb` in
  [mri-rust/homebrew-tap](https://github.com/mri-rust/homebrew-tap).
  The tap's install workflow exercises the fully qualified install on
  Apple Silicon and the short name with formula-specific trust on Intel.
  Both run `brew test mri`.
- Scoop maintainers copy `mri.json` to `bucket/mri.json` in
  `mri-rust/scoop-bucket`.
- Submit the exact tested `.nupkg` from the GitHub release to Chocolatey
  Community Repository. The Windows packaging job checks installation,
  N4 processing and uninstallation before upload.
- Place the two released Debian packages in `target/dist`. With dpkg-dev
  and GnuPG installed, run `GPG_KEY_ID=FINGERPRINT cargo xtask apt-repo`.
  This prepares a signed flat repository under `target/apt/` and exports
  the public key only. Host that directory over HTTPS and publish the
  fingerprint independently. For an isolated installation test use
  `cargo xtask test-apt` with Podman. Its temporary signing identity and
  `target/apt-test/` output are for tests only.

See [INSTALL.md](../INSTALL.md) for end-user setup.
