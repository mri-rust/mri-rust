//! Generate the documentation viewer's 8-bit intensity buffer.
fn main() -> std::io::Result<()> {
    let v = mri_fake::phantom([128, 128, 41], 42).unwrap();
    let bytes: Vec<u8> = v
        .voxels()
        .iter()
        .map(|v| (v * 2.55).round() as u8)
        .collect();
    std::fs::write("mri-rust.github.io/static/phantom.u8", bytes)
}
