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

See the [snapshot specification](https://github.com/mri-rust/mri-rust/blob/main/spec/index.md#png-snapshots)
for orientation, aspect ratio, size limits and windowing.
