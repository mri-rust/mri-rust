//! In-memory NIfTI viewer bridge. Compile for wasm32-wasip1.
//! The host supplies a command byte separately from the selected file.
use mri_core::{Geometry, Timing};
use mri_process::{
    VoxelBox, sample_stats, spacing_mm, spatial_info, voxel_affine_mm, voxel_volume_mm3,
};
use mri_render::{IntensityWindow, Plane, SignalTrace};
use serde_json::json;
use std::io::{self, Read, Write};

const MAX_FILE: u64 = 64 * 1024 * 1024;
const MAX_SAMPLES: usize = 8 * 1024 * 1024;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn preview(
    shape: [usize; 3],
    geometry: &Geometry,
    samples: &[f32],
    timing: Option<Timing>,
) -> Result<Vec<u8>> {
    if shape.iter().any(|&n| n > 1024) {
        return Err("axis limit".into());
    }
    let frames = samples.len() / shape.iter().product::<usize>();
    let spacing = spacing_mm(geometry)?;
    let info = spatial_info(geometry, shape)?;
    // Keep tilted grids in storage order. Never attach anatomical labels
    // to an oblique plane or silently resample it.
    let native = info
        .obliquity_deg
        .iter()
        .any(|&angle| angle > Plane::MAX_TILT_DEG);
    let (axes, reverse) = if native {
        ([0, 1, 2], [false; 3])
    } else {
        let axial = Plane::Axial.view_grid(geometry, shape)?;
        (
            axial.axes,
            [
                axial.flip[0],
                !axial.flip[1],
                info.directions[axial.axes[2]][2] < 0.,
            ],
        )
    };
    let world: Vec<u8> = voxel_affine_mm(geometry)?
        .into_iter()
        .flatten()
        .flat_map(f64::to_le_bytes)
        .collect();
    // One range for all frames preserves changes in signal during playback.
    let range = sample_stats(samples)?;
    let header = serde_json::to_vec(&json!({
        "shape": shape, "spacing": spacing, "axes": axes, "reverse": reverse,
        "voxelMm3": voxel_volume_mm3(geometry)?,
        "native": native, "world": world, "range": [range.min, range.max],
        "frames": frames, "series": timing.is_some(),
        "interval": timing.and_then(Timing::interval_seconds),
        "offset": timing.and_then(Timing::offset_seconds)
    }))?;
    let mut result = Vec::with_capacity(4 + header.len() + samples.len() * 6);
    result.extend_from_slice(&(header.len() as u32).to_le_bytes());
    result.extend_from_slice(&header);
    let window = IntensityWindow::auto(range);
    for &raw in samples {
        result.push(window.gray(raw));
        result.push(if range.normalized(raw) >= 0.5 { 255 } else { 0 });
        result.extend_from_slice(&raw.to_le_bytes());
    }
    Ok(result)
}

fn demo() -> Result<Vec<u8>> {
    let shape = [64, 64, 32];
    let series = mri_fake::moving(shape, 16, 42)?;
    preview(
        shape,
        &series.geometry,
        series.voxels(),
        Some(series.timing),
    )
}

fn read<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

// The cursor request contains three u16 indices and the opaque 96-byte
// transform from the preview. No image bytes are required.
fn coordinates(input: &mut impl Read) -> Result<Vec<u8>> {
    let mut point = [0.; 3];
    for index in &mut point {
        *index = f64::from(u16::from_le_bytes(read(input)?));
    }
    let mut result = Vec::with_capacity(24);
    for _ in 0..3 {
        let mut value = 0.;
        for index in point {
            value += index * f64::from_le_bytes(read(input)?);
        }
        value += f64::from_le_bytes(read(input)?);
        result.extend_from_slice(&value.to_le_bytes());
    }
    Ok(result)
}

// Stream six-byte display records in blocks. Return one gray byte per
// voxel, leaving the original values and mask unchanged.
fn contrast(input: &mut impl Read) -> Result<Vec<u8>> {
    let low = f32::from_le_bytes(read(input)?);
    let high = f32::from_le_bytes(read(input)?);
    let window = IntensityWindow::new(low, high)?;
    let count = u32::from_le_bytes(read(input)?) as usize;
    if !(1..=MAX_SAMPLES).contains(&count) {
        return Err("sample limit".into());
    }
    let mut gray = vec![0; count];
    display_values(input, &mut gray, |value| window.gray(value))?;
    Ok(gray)
}

fn display_values<T>(
    input: &mut impl Read,
    output: &mut [T],
    map: impl Fn(f32) -> T,
) -> io::Result<()> {
    let mut block = [0; 6 * 1024];
    for pixels in output.chunks_mut(1024) {
        let records = &mut block[..6 * pixels.len()];
        input.read_exact(records)?;
        for (pixel, &[_, _, a, b, c, d]) in pixels.iter_mut().zip(records.as_chunks::<6>().0) {
            *pixel = map(f32::from_le_bytes([a, b, c, d]));
        }
    }
    Ok(())
}

// Receive only the chosen voxel's little-endian intensity bytes. This keeps
// each interaction bounded by the frame count, regardless of the grid size.
fn signal(input: &mut impl Read) -> Result<Vec<u8>> {
    let frames = usize::from(u16::from_le_bytes(read(input)?));
    let columns = usize::from(u16::from_le_bytes(read(input)?));
    if !(1..=32767).contains(&frames) || !(1..=1024).contains(&columns) {
        return Err("invalid signal plot dimensions".into());
    }
    let mut bytes = vec![0; frames * 4];
    input.read_exact(&mut bytes)?;
    let samples: Vec<_> = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(f32::from_le_bytes)
        .collect();
    let trace = SignalTrace::new(&samples, columns)?;
    let stats = trace.stats;
    Ok(serde_json::to_vec(&json!({
        "min": f64::from(stats.min), "max": f64::from(stats.max), "mean": stats.mean,
        "minFrame": stats.min_frame, "maxFrame": stats.max_frame,
        "stdDev": stats.std_dev, "tsnr": stats.tsnr, "indices": trace.indices
    }))?)
}

fn triple(input: &mut impl Read) -> io::Result<[usize; 3]> {
    let mut point = [0; 3];
    for index in &mut point {
        *index = usize::from(u16::from_le_bytes(read(input)?));
    }
    Ok(point)
}

// Take corners from the UI, then use only scaled values, regardless of
// contrast or mask mode. The static phantom's display values are rounded,
// so recreate the original float32 samples for that preview.
fn measure(input: &mut impl Read, phantom: bool) -> Result<Vec<u8>> {
    let first = triple(input)?;
    let last = triple(input)?;
    let (region, voxel_mm3, means) = if phantom {
        let image = mri_fake::phantom([128, 128, 41], 42)?;
        let region = VoxelBox::new(image.shape(), first, last)?;
        (
            region,
            voxel_volume_mm3(&image.geometry)?,
            region.mean_signal(image.voxels())?,
        )
    } else {
        let shape = triple(input)?;
        let region = VoxelBox::new(shape, first, last)?;
        let frames = usize::from(u16::from_le_bytes(read(input)?));
        let count = mri_core::series_count([shape[0], shape[1], shape[2], frames])?;
        let voxel_mm3 = f64::from_le_bytes(read(input)?);
        if count > MAX_SAMPLES || !voxel_mm3.is_finite() || voxel_mm3 <= 0. {
            return Err("invalid region input".into());
        }
        let mut samples = vec![0.; count];
        display_values(input, &mut samples, std::convert::identity)?;
        (region, voxel_mm3, region.mean_signal(&samples)?)
    };
    let mut data = Vec::with_capacity(12 + 4 * means.len());
    data.extend_from_slice(&(region.count() as u32).to_le_bytes());
    data.extend_from_slice(&(voxel_mm3 * region.count() as f64).to_le_bytes());
    for mean in means {
        data.extend_from_slice(&mean.to_le_bytes());
    }
    Ok(data)
}

// Render only the central plane of the synthetic 128 × 128 × 41 phantom.
// Its normalized z coordinate is identical to a single slice at depth 1.
fn flair(input: &mut impl Read) -> Result<Vec<u8>> {
    use mri_flair::Sequence;
    let [percent] = read(input)?;
    if !(50..=100).contains(&percent) {
        return Err("demo inversion factor out of range".into());
    }
    let factor = f64::from(percent) / 100.;
    let ti = f64::from_le_bytes(read(input)?);
    let [t1, t2, pd] = mri_fake::PHANTOM_FLUID.map(f64::from);
    let null = Sequence::nulling_with_factor(9000., 100., t1, factor)?;
    let at = |ms| Sequence::new(9000., ms, 100.)?.with_inversion_factor(factor);
    let sequence = if ti == 0. {
        null
    } else if (500. ..=4000.).contains(&ti) {
        at(ti)?
    } else {
        return Err("demo inversion time out of range".into());
    };
    let image = mri_fake::relaxation_phantom([128, 128, 1], mri_fake::Contrast::Flair(sequence))?;
    let slice = mri_render::Snapshot {
        window: Some([0., 0.5]),
        ..Default::default()
    }
    .render(&image, None)?;
    let mut result = sequence.ti_ms().to_le_bytes().to_vec();
    result.extend_from_slice(&null.ti_ms().to_le_bytes());
    result.extend_from_slice(&sequence.signed_signal(t1, t2, pd)?.to_le_bytes());
    for point in [[73, 64, 0], [64, 64, 0], [89, 70, 0]] {
        result.extend_from_slice(
            &image
                .get(point)
                .ok_or("missing phantom point")?
                .to_le_bytes(),
        );
    }
    for point in at(500.)?.sweep(4000., 351, t1, t2, pd)? {
        result.extend_from_slice(&(point.signed_signal as f32).to_le_bytes());
    }
    result.extend_from_slice(slice.pixels());
    Ok(result)
}

// The comparison is limited to the eight bundled synthetic measurements.
// Each bit selects a delay to withhold. Zero tests each delay in turn.
fn compare_flair(input: &mut impl Read) -> Result<Vec<u8>> {
    let [percent, bits] = read(input)?;
    if !(50..=100).contains(&percent) {
        return Err("demo inversion factor out of range".into());
    }
    let table = include_str!("flair.tsv");
    let data = mri_flair::Measurement::parse_table(table)?;
    if data.len() != 8 || data.windows(2).any(|pair| pair[0].ti_ms >= pair[1].ti_ms) {
        return Err("expected eight increasing delays".into());
    }
    let held: Vec<_> = data
        .iter()
        .enumerate()
        .filter(|(i, _)| bits & (1 << i) != 0)
        .map(|(_, row)| row.ti_ms)
        .collect();
    let [t1_ms, t2_ms, _] = mri_fake::PHANTOM_FLUID.map(f64::from);
    let model = mri_flair::PhantomModel {
        tr_ms: 9000.,
        te_ms: 100.,
        t1_ms,
        t2_ms,
        inversion_factor: f64::from(percent) / 100.,
    };
    let (samples, mut report) = if bits == 0 {
        let r = model.leave_one_ti_out(&data)?;
        // The demo has one row per TI in the same order as the folds.
        let scales: Vec<_> = r.folds.iter().map(|fold| fold.scale).collect();
        (
            r.samples,
            json!({
                "scales":scales, "bias":r.held_out.bias, "mae":r.held_out.mae, "test":r.held_out.rmse
            }),
        )
    } else {
        let r = model.compare(&data, &held)?;
        (
            r.samples,
            json!({
                "scale":r.scale, "fit":r.calibration.rmse, "test":r.held_out.rmse, "held":held
            }),
        )
    };
    report["rows"] = samples
        .iter()
        .map(|p| {
            json!({
                "time":p.observed.ti_ms, "observed":p.observed.magnitude, "predicted":p.predicted,
                "error":p.residual, "held":p.held_out
            })
        })
        .collect();
    report["table"] = json!(table);
    Ok(serde_json::to_vec(&report)?)
}

fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    // Stable failures never expose image contents or free-text metadata.
    let data = match read(&mut input)? {
        [0] => {
            let mut file = input.take(MAX_FILE + 1);
            match mri_nifti::read_image_stream(&mut file, MAX_SAMPLES) {
                Ok((header, samples)) if file.limit() > 0 => {
                    let shape = [header.shape[0], header.shape[1], header.shape[2]];
                    preview(shape, &header.geometry, &samples, header.timing)
                        .unwrap_or_else(|_| vec![2])
                }
                _ => vec![1],
            }
        }
        [1] => coordinates(&mut input).unwrap_or_default(),
        [2] => contrast(&mut input).unwrap_or_default(),
        [3] => demo().unwrap_or_default(),
        [4] => signal(&mut input).unwrap_or_default(),
        [5] => measure(&mut input, false).unwrap_or_default(),
        [6] => measure(&mut input, true).unwrap_or_default(),
        [7] => flair(&mut input).unwrap_or_default(),
        [8] => compare_flair(&mut input).unwrap_or_default(),
        _ => vec![],
    };
    io::stdout().lock().write_all(&data)
}
