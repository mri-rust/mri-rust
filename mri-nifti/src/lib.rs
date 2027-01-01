//! Read and write single-file NIfTI-1 MRI volumes.
//!
//! Both operations use the filename suffix to select compression. Output is
//! float32 with the original spatial calibration and no free-text fields.
use flate2::read::GzDecoder;
use mri_core::{Geometry, Series, Timing, Volume, series_count, voxel_count};
use ndarray::{ArrayView3, ArrayView4, ShapeBuilder};
use nifti::{InMemNiftiVolume, IntoNdArray, NiftiHeader, NiftiType, writer::WriterOptions};
use std::{
    fs::File,
    io::{self, BufReader, Read},
    path::Path,
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

fn suffix(path: &Path) -> Result<&'static str> {
    let name = path
        .file_name()
        .ok_or("missing image filename")?
        .to_string_lossy();
    [".nii.gz", ".nii"]
        .into_iter()
        .find(|s| name.ends_with(s))
        .ok_or_else(|| "expected a .nii or .nii.gz file".into())
}

/// Read a 3-D scalar NIfTI-1 image and apply intensity scaling once.
pub fn read(path: impl AsRef<Path>) -> Result<Volume> {
    let (h, values) = decode(path.as_ref(), 3, None)?;
    volume(&h, values)
}

/// Extract a zero-based 3-D frame, streaming past preceding voxels without
/// loading the whole series. The unread tail is not verified in this mode.
pub fn read_frame(path: impl AsRef<Path>, index: usize) -> Result<Volume> {
    let (h, values) = decode(path.as_ref(), 4, Some(index))?;
    volume(&h, values)
}

fn volume(h: &NiftiHeader, values: Vec<f32>) -> Result<Volume> {
    let mut out = Volume::new([h.dim[1], h.dim[2], h.dim[3]].map(usize::from), values)?;
    out.geometry = geometry(h);
    Ok(out)
}

/// Read an entire 4-D scalar series with a bounded total sample count.
pub fn read_series(path: impl AsRef<Path>) -> Result<Series> {
    let (h, values) = decode(path.as_ref(), 4, None)?;
    let mut out = Series::new(
        [h.dim[1], h.dim[2], h.dim[3], h.dim[4]].map(usize::from),
        values,
    )?;
    out.geometry = geometry(&h);
    out.timing = Timing {
        step: h.pixdim[4],
        offset: h.toffset,
        units: h.xyzt_units & 56,
    };
    Ok(out)
}

fn decode(path: &Path, rank: u16, frame: Option<usize>) -> Result<(NiftiHeader, Vec<f32>)> {
    let compressed = suffix(path)? == ".nii.gz";
    let file = BufReader::new(File::open(path)?);
    let mut input: Box<dyn Read> = if compressed {
        Box::new(GzDecoder::new(file))
    } else {
        Box::new(file)
    };
    let h = NiftiHeader::from_reader(&mut input)?;
    if h.sizeof_hdr != 348 || h.magic != *b"n+1\0" || h.dim[0] != rank {
        return Err(format!("expected a single-file {rank}-D NIfTI-1 image").into());
    }
    let [width, height, depth, frames] = [h.dim[1], h.dim[2], h.dim[3], h.dim[4]].map(usize::from);
    let n = voxel_count([width, height, depth])?;
    if rank == 4 {
        series_count([width, height, depth, frames])?;
    }
    if frame.is_some_and(|i| i >= frames) {
        return Err("frame index out of range".into());
    }
    use NiftiType::*;
    let datatype = h.data_type()?;
    if !matches!(
        datatype,
        Uint8 | Int8 | Uint16 | Int16 | Uint32 | Int32 | Uint64 | Int64 | Float32 | Float64
    ) || h.bitpix != (datatype.size_of() * 8) as i16
    {
        return Err("unsupported or inconsistent NIfTI scalar datatype".into());
    }
    // Bound the work spent skipping optional extensions, even for a gzip stream.
    if !(352.0..=16777216.0).contains(&h.vox_offset) || h.vox_offset.fract() != 0. {
        return Err("invalid NIfTI voxel offset or extensions exceed 16 MiB".into());
    }
    let skip = h.vox_offset as u64 - 348 + (frame.unwrap_or(0) * n * datatype.size_of()) as u64;
    if io::copy(&mut input.by_ref().take(skip), &mut io::sink())? != skip {
        return Err("truncated NIfTI header or preceding frames".into());
    }
    let mut layout = h.clone();
    if frame.is_some() {
        layout.dim[0] = 3;
        layout.dim[4] = 1;
    }
    let raw = InMemNiftiVolume::from_reader(&mut input, &layout)?;
    // Reach the gzip trailer so a checksum failure is reported to the caller.
    if frame.is_none() && input.read(&mut [0])? != 0 {
        return Err("unexpected data after NIfTI volume".into());
    }
    let (values, _) = raw.into_ndarray::<f32>()?.into_raw_vec_and_offset();
    Ok((h, values))
}

fn geometry(h: &NiftiHeader) -> Geometry {
    Geometry {
        spacing: [h.pixdim[1], h.pixdim[2], h.pixdim[3]],
        units: h.xyzt_units & 7,
        qform_code: h.qform_code,
        qfac: h.pixdim[0],
        quaternion: [h.quatern_b, h.quatern_c, h.quatern_d],
        offset: [h.quatern_x, h.quatern_y, h.quatern_z],
        sform_code: h.sform_code,
        affine: [h.srow_x, h.srow_y, h.srow_z],
    }
}

/// Write a new image. Refuse to replace any existing path, including the input.
pub fn write(path: impl AsRef<Path>, volume: &Volume) -> Result<()> {
    encode(
        path.as_ref(),
        &volume.geometry,
        volume.voxels().len(),
        |tmp, h| {
            let data = ArrayView3::from_shape(volume.shape().f(), volume.voxels())?;
            WriterOptions::new(tmp)
                .reference_header(h)
                .write_nifti(&data)?;
            Ok(())
        },
    )
}

/// Write a new float32 series with spatial geometry and fourth-axis timing.
pub fn write_series(path: impl AsRef<Path>, series: &Series) -> Result<()> {
    encode(
        path.as_ref(),
        &series.geometry,
        series.voxels().len(),
        |tmp, h| {
            h.pixdim[4] = series.timing.step;
            h.toffset = series.timing.offset;
            h.xyzt_units |= series.timing.units & 56;
            let data = ArrayView4::from_shape(series.shape().f(), series.voxels())?;
            WriterOptions::new(tmp)
                .reference_header(h)
                .write_nifti(&data)?;
            Ok(())
        },
    )
}

fn encode(
    path: &Path,
    g: &Geometry,
    len: usize,
    write_data: impl FnOnce(&Path, &mut NiftiHeader) -> Result<()>,
) -> Result<()> {
    let ext = suffix(path)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = tempfile::Builder::new().suffix(ext).tempfile_in(parent)?;

    let mut header = NiftiHeader {
        xyzt_units: g.units,
        qform_code: g.qform_code,
        sform_code: g.sform_code,
        quatern_b: g.quaternion[0],
        quatern_c: g.quaternion[1],
        quatern_d: g.quaternion[2],
        quatern_x: g.offset[0],
        quatern_y: g.offset[1],
        quatern_z: g.offset[2],
        srow_x: g.affine[0],
        srow_y: g.affine[1],
        srow_z: g.affine[2],
        ..NiftiHeader::default()
    };
    header.pixdim[0] = g.qfac;
    header.pixdim[1..4].copy_from_slice(&g.spacing);
    write_data(temp.path(), &mut header)?;
    if ext == ".nii" && temp.as_file().metadata()?.len() != 352 + len as u64 * 4 {
        return Err("incomplete NIfTI write".into());
    }
    temp.persist_noclobber(path).map_err(|err| err.error)?;
    Ok(())
}
