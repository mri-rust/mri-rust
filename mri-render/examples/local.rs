//! In-memory NIfTI viewer bridge. Compile for wasm32-wasip1.
//! Input is a single 3D file, without a path. Emit only display data.
use mri_core::Volume;
use mri_process::{normalize, spacing_mm, spatial_info};
use mri_render::Plane;
use serde_json::json;
use std::io::{self, Read, Write};

const MAX_FILE: u64 = 64 * 1024 * 1024;
const MAX_SAMPLES: usize = 8 * 1024 * 1024;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn preview(image: Volume) -> Result<Vec<u8>> {
    let shape = image.shape();
    if shape.iter().any(|&n| n > 1024) {
        return Err("axis limit".into());
    }
    let spacing = spacing_mm(&image.geometry)?;
    let info = spatial_info(&image.geometry, shape)?;
    let axial = Plane::Axial.view(&image)?;
    let axes = axial.axes;
    let reverse = [
        axial.flip[0],
        !axial.flip[1],
        info.directions[axes[2]][2] < 0.,
    ];
    // Only use separable coordinate tables when the effect of all discarded
    // off-axis terms is below 0.001 mm across the entire image.
    let mut world = Vec::new();
    for (r, &axis) in axes.iter().enumerate() {
        let step = |i: usize| spacing[i] * info.directions[i][r];
        let drift: f64 = (0..3)
            .filter(|&i| i != axis)
            .map(|i| step(i).abs() * (shape[i] - 1) as f64)
            .sum();
        if drift > 0.001 {
            return Err("oblique".into());
        }
        world.push(
            (0..shape[axis])
                .map(|i| info.origin_mm[r] + step(axis) * i as f64)
                .collect::<Vec<_>>(),
        );
    }
    let header = serde_json::to_vec(&json!({
        "shape": shape, "spacing": spacing, "axes": axes, "reverse": reverse, "world": world
    }))?;
    let mut display = image.clone();
    normalize(&mut display)?;
    let mut result = Vec::with_capacity(4 + header.len() + image.voxels().len() * 6);
    result.extend_from_slice(&(header.len() as u32).to_le_bytes());
    result.extend_from_slice(&header);
    for (&raw, &level) in image.voxels().iter().zip(display.voxels()) {
        result.push((level * 255.).round() as u8);
        result.push(if level >= 0.5 { 255 } else { 0 });
        result.extend_from_slice(&raw.to_le_bytes());
    }
    Ok(result)
}

fn main() -> io::Result<()> {
    let mut input = io::stdin().lock().take(MAX_FILE + 1);
    // Stable one-byte failures never expose image contents or free-text metadata.
    let data = match mri_nifti::read_stream(&mut input, MAX_SAMPLES) {
        Ok(image) if input.limit() > 0 => preview(image).unwrap_or_else(|_| vec![2]),
        _ => vec![1],
    };
    io::stdout().lock().write_all(&data)
}
