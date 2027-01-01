//! Build the fixed synthetic display data for the documentation viewer.
use mri_render::{Plane, Slices, Snapshot};

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let image = mri_fake::phantom([128, 128, 41], 42)?;
    // Native planes retain the original x-fastest order for all three views.
    let pixels = Snapshot {
        plane: Plane::K,
        slices: Slices::Grid {
            columns: 1,
            rows: image.shape()[2],
        },
        window: Some([0., 100.]),
    }
    .render(&image, None)?;
    let mut mask = image.clone();
    mri_process::normalize(&mut mask)?;
    mri_process::threshold(&mut mask, 0.5)?;
    let mut bytes = Vec::with_capacity(image.voxels().len() * 4);
    for ((&value, &gray), &label) in image
        .voxels()
        .iter()
        .zip(pixels.pixels())
        .zip(mask.voxels())
    {
        // Two display bytes, followed by the original intensity in hundredths.
        let [lo, hi] = ((f64::from(value) * 100.).round() as u16).to_le_bytes();
        bytes.extend_from_slice(&[gray, (label * 255.) as u8, lo, hi]);
    }
    std::fs::write("mri-rust.github.io/static/phantom.bin", bytes)?;
    Ok(())
}
