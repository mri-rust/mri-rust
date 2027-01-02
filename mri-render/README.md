# mri-render

Render a scalar `mri_core::Volume` as a grayscale slice or montage.
An optional matching binary mask adds an orange overlay. The library
returns pixels in memory and can write a PNG to any Rust writer.

```rust
use mri_render::{Plane, Slices, Snapshot};

fn montage(image: &mri_core::Volume) -> Result<Vec<u8>, Box<dyn std::error::Error + Send + Sync>> {
    let options = Snapshot {
        plane: Plane::Axial,
        slices: Slices::Grid { columns: 4, rows: 2 },
        window: Some([0., 100.]),
    };
    let raster = options.render(image, None)?;
    let mut bytes = Vec::new();
    raster.write_png(&mut bytes)?;
    Ok(bytes)
}
```

This example needs at least eight axial slices. Use `Snapshot::default()`
for the middle axial slice with the full image range. Anatomical views
require axis-aligned spatial transforms. Use `Plane::I`, `Plane::J` or
`Plane::K` for native slices of an oblique volume. The corresponding
wrapper feature is `mri/render`.

Call `raster.ascii(80, 40)?` for a plain text view up to 80 columns wide
and 40 lines high. The renderer uses area averages for grayscale and
marks any mask coverage with `X`. Each tile gets a whole number of cells.
The result includes trailing spaces and a final newline.

For images in the same world space, create a `ContactSheet` with an RAS
centre and millimetres per pixel. Use `place` on each frame of interest,
`mark_failed` for unusable inputs and `write_png` for the complete sheet.

For a 4D voxel time course, `SignalTrace::new(&samples, columns)` returns
ordered frame indices for drawing a line and statistics from every frame.
Long signals keep the endpoints and each block's extremes. Use the original
samples for exact cursor values between plotted points.

See the [snapshot specification](https://github.com/mri-rust/mri-rust/blob/main/spec/index.md#png-snapshots)
for orientation, aspect ratio, size limits and windowing.
