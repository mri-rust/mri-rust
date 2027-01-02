//! Read and write single-file NIfTI-1 MRI volumes.
//!
//! Both operations use the filename suffix to select compression. Output is
//! float32 with the original spatial calibration and no free-text fields.
use flate2::read::GzDecoder;
use mri_core::{Geometry, Series, Timing, Volume, voxel_count};
use ndarray::{ArrayView3, ArrayView4, ShapeBuilder};
use nifti::{InMemNiftiVolume, IntoNdArray, NiftiHeader, NiftiType, writer::WriterOptions};
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Maximum total sample count when inspecting a header or reading frames.
/// Each individual frame and every full-buffer read still obey MAX_VOXELS.
pub const MAX_STREAM_SAMPLES: usize = 1 << 31;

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

/// Structural metadata without filenames, free text, extensions or voxel values.
#[derive(Clone, Debug, PartialEq)]
pub struct Header {
    /// X, Y, Z and (for a series) the number of frames.
    pub shape: Vec<usize>,
    /// On-disk scalar representation, before applying intensity scaling.
    pub datatype: &'static str,
    pub geometry: Geometry,
    /// Present only for a four-dimensional series.
    pub timing: Option<Timing>,
}

/// Inspect a scalar 3-D or 4-D NIfTI-1 header. Reads just 348 uncompressed
/// bytes. A valid header does not guarantee intact voxels or a valid gzip trailer.
pub fn read_header(path: impl AsRef<Path>) -> Result<Header> {
    let (_, header) = parse_header(&mut open(path.as_ref())?)?;
    Ok(header)
}

/// Read the original metadata and scaled 3-D samples in one pass.
pub fn read_with_header(path: impl AsRef<Path>) -> Result<(Header, Volume)> {
    let (header, values) = decode(path.as_ref(), Some(3))?;
    let image = volume(&header, values)?;
    Ok((header, image))
}

/// Read a complete 3-D or 4-D image in one pass, returning the structural
/// header and scaled samples in x-fastest, frame-last order.
pub fn read_image(path: impl AsRef<Path>) -> Result<(Header, Vec<f32>)> {
    decode(path.as_ref(), None)
}

/// Read a 3-D scalar NIfTI-1 image and apply intensity scaling once.
pub fn read(path: impl AsRef<Path>) -> Result<Volume> {
    Ok(read_with_header(path)?.1)
}

/// Extract a zero-based 3-D frame. Seek directly in plain files and stream
/// past preceding gzip data. The unread tail is not verified in this mode.
pub fn read_frame(path: impl AsRef<Path>, index: usize) -> Result<Volume> {
    let path = path.as_ref();
    if suffix(path)? == ".nii.gz" {
        extract_frame(&mut BufReader::new(open(path)?), index, skip)
    } else {
        extract_frame(&mut File::open(path)?, index, |file, bytes| {
            if !file.metadata()?.is_file() {
                return skip(file, bytes);
            }
            file.seek(SeekFrom::Start(348 + bytes))?;
            Ok(())
        })
    }
}

fn extract_frame<R: Read>(
    input: &mut R,
    index: usize,
    advance: impl FnOnce(&mut R, u64) -> Result<()>,
) -> Result<Volume> {
    let (mut layout, header) = parse_header(input)?;
    if header.timing.is_none() {
        return Err("expected a 4-D image, found 3-D".into());
    }
    if index >= header.shape[3] {
        return Err("frame index out of range".into());
    }
    let n: usize = header.shape[..3].iter().product();
    let offset = index as u64 * n as u64 * layout.data_type()?.size_of() as u64;
    advance(input, layout.vox_offset as u64 - 348 + offset)?;
    layout.dim[0] = 3;
    layout.dim[4] = 1;
    volume(&header, read_values(input, &layout)?)
}

/// Visit a 3-D image once or a 4-D series in frame order without retaining
/// prior frames. Frame indices start at zero. Only commit results after this
/// returns successfully, since a later frame or the gzip trailer can fail.
pub fn visit_frames(
    path: impl AsRef<Path>,
    visit: impl FnMut(usize, &Volume) -> Result<()>,
) -> Result<Header> {
    visit_path(path.as_ref(), false, visit)
}

/// Like [`visit_frames`], but require a 4-D input before decoding any voxels.
pub fn visit_series(
    path: impl AsRef<Path>,
    visit: impl FnMut(usize, &Volume) -> Result<()>,
) -> Result<Header> {
    visit_path(path.as_ref(), true, visit)
}

fn visit_path(
    path: &Path,
    series_only: bool,
    mut visit: impl FnMut(usize, &Volume) -> Result<()>,
) -> Result<Header> {
    let compressed = suffix(path)? == ".nii.gz";
    let mut source = BufReader::new(File::open(path)?);
    if compressed {
        let mut decoder = flate2::bufread::GzDecoder::new(&mut source);
        let header = visit_stream(&mut decoder, series_only, &mut visit)?;
        if source.read(&mut [0])? != 0 {
            return Err("unexpected data after NIfTI gzip member".into());
        }
        Ok(header)
    } else {
        visit_stream(&mut source, series_only, &mut visit)
    }
}

fn visit_stream(
    input: &mut impl Read,
    series_only: bool,
    visit: &mut impl FnMut(usize, &Volume) -> Result<()>,
) -> Result<Header> {
    let (mut layout, header) = parse_header(input)?;
    if series_only && header.timing.is_none() {
        return Err("expected a 4-D image, found 3-D".into());
    }
    skip(input, layout.vox_offset as u64 - 348)?;
    layout.dim[0] = 3;
    layout.dim[4] = 1;
    for index in 0..header.shape.get(3).copied().unwrap_or(1) {
        let frame = volume(&header, read_values(input, &layout)?)?;
        visit(index, &frame)?;
    }
    finish(input)?;
    Ok(header)
}

fn volume(h: &Header, values: Vec<f32>) -> Result<Volume> {
    let mut out = Volume::new(h.shape[..3].try_into()?, values)?;
    out.geometry = h.geometry.clone();
    Ok(out)
}

/// Read an entire 4-D scalar series with a bounded total sample count.
pub fn read_series(path: impl AsRef<Path>) -> Result<Series> {
    let (h, values) = decode(path.as_ref(), Some(4))?;
    let mut out = Series::new(h.shape.as_slice().try_into()?, values)?;
    out.geometry = h.geometry;
    out.timing = h.timing.ok_or("expected 4-D timing metadata")?;
    Ok(out)
}

fn open(path: &Path) -> Result<Box<dyn Read>> {
    let compressed = suffix(path)? == ".nii.gz";
    let file = File::open(path)?;
    Ok(if compressed {
        Box::new(GzDecoder::new(file))
    } else {
        Box::new(file)
    })
}

fn parse_header(input: &mut impl Read) -> Result<(NiftiHeader, Header)> {
    // Bound reads before buffering so a plain file or stream stops exactly
    // at the extension flag, even when the voxel payload is absent.
    let mut bytes = [0; 348];
    input.read_exact(&mut bytes)?;
    let h = NiftiHeader::from_reader(&bytes[..])?;
    if h.sizeof_hdr != 348 || h.magic != *b"n+1\0" || !matches!(h.dim[0], 3 | 4) {
        return Err("expected a single-file 3-D or 4-D NIfTI-1 image".into());
    }
    let [width, height, depth, frames] = [h.dim[1], h.dim[2], h.dim[3], h.dim[4]].map(usize::from);
    let frame_samples = voxel_count([width, height, depth])?;
    if h.dim[0] == 4 {
        if !(1..=32767).contains(&frames) {
            return Err("expected 1 to 32767 frames".into());
        }
        if frames > MAX_STREAM_SAMPLES / frame_samples {
            return Err("series exceeds the streaming limit of 2147483648 samples".into());
        }
    }
    use NiftiType::*;
    let datatype = h.data_type()?;
    let name = match datatype {
        Uint8 => "uint8",
        Int8 => "int8",
        Uint16 => "uint16",
        Int16 => "int16",
        Uint32 => "uint32",
        Int32 => "int32",
        Uint64 => "uint64",
        Int64 => "int64",
        Float32 => "float32",
        Float64 => "float64",
        _ => return Err("unsupported NIfTI scalar datatype".into()),
    };
    if h.bitpix != (datatype.size_of() * 8) as i16 {
        return Err("unsupported or inconsistent NIfTI scalar datatype".into());
    }
    // Bound the work spent skipping optional extensions, even for a gzip stream.
    if !(352.0..=16777216.0).contains(&h.vox_offset) || h.vox_offset.fract() != 0. {
        return Err("invalid NIfTI voxel offset or extensions exceed 16 MiB".into());
    }
    let header = Header {
        shape: h.dim[1..=usize::from(h.dim[0])]
            .iter()
            .copied()
            .map(usize::from)
            .collect(),
        datatype: name,
        geometry: geometry(&h),
        timing: (h.dim[0] == 4).then_some(Timing {
            step: h.pixdim[4],
            offset: h.toffset,
            units: h.xyzt_units & 56,
        }),
    };
    Ok((h, header))
}

fn decode(path: &Path, rank: Option<u16>) -> Result<(Header, Vec<f32>)> {
    decode_stream(BufReader::new(open(path)?), rank, mri_core::MAX_VOXELS)
}

/// Read one complete 3-D NIfTI image from a stream. Detect gzip by its
/// signature and enforce the caller's sample limit before reading voxels.
/// The workspace limits on shape, extension length and sample count still apply.
pub fn read_stream(source: impl Read, max_voxels: usize) -> Result<Volume> {
    let (header, values) = read_complete(source, Some(3), max_voxels)?;
    volume(&header, values)
}

/// Read a complete 3-D or 4-D single-file NIfTI from a plain or gzip stream.
/// Samples are scaled once, x fastest and frame slowest. The limit covers
/// all frames together and is checked before reading the voxel payload.
pub fn read_image_stream(source: impl Read, max_samples: usize) -> Result<(Header, Vec<f32>)> {
    read_complete(source, None, max_samples)
}

fn read_complete(
    mut source: impl Read,
    rank: Option<u16>,
    max_samples: usize,
) -> Result<(Header, Vec<f32>)> {
    let mut signature = [0; 2];
    source.read_exact(&mut signature)?;
    let stream = signature.as_slice().chain(source);
    if signature == [0x1f, 0x8b] {
        let mut input = flate2::bufread::GzDecoder::new(BufReader::new(stream));
        let image = decode_stream(&mut input, rank, max_samples)?;
        if input.into_inner().read(&mut [0])? != 0 {
            return Err("unexpected data after NIfTI gzip member".into());
        }
        Ok(image)
    } else {
        decode_stream(BufReader::new(stream), rank, max_samples)
    }
}

fn decode_stream(
    mut input: impl Read,
    rank: Option<u16>,
    max_voxels: usize,
) -> Result<(Header, Vec<f32>)> {
    let (layout, header) = parse_header(&mut input)?;
    if let Some(rank) = rank
        && layout.dim[0] != rank
    {
        return Err(format!("expected a {rank}-D image, found {}-D", layout.dim[0]).into());
    }
    // The streaming bound permits a larger product than a complete buffer.
    let samples: usize = header.shape.iter().product();
    if samples > max_voxels.min(mri_core::MAX_VOXELS) {
        return Err("image exceeds the requested voxel limit".into());
    }
    skip(&mut input, layout.vox_offset as u64 - 348)?;
    let values = read_values(&mut input, &layout)?;
    finish(&mut input)?;
    Ok((header, values))
}

fn skip(input: &mut impl Read, skip: u64) -> Result<()> {
    if io::copy(&mut input.take(skip), &mut io::sink())? != skip {
        return Err("truncated NIfTI header or preceding frames".into());
    }
    Ok(())
}

fn read_values(input: &mut impl Read, layout: &NiftiHeader) -> Result<Vec<f32>> {
    let raw = InMemNiftiVolume::from_reader(input, layout)?;
    let (values, _) = raw.into_ndarray::<f32>()?.into_raw_vec_and_offset();
    Ok(values)
}

fn finish(input: &mut impl Read) -> Result<()> {
    // Reach the gzip trailer so a checksum failure is reported to the caller.
    if input.read(&mut [0])? != 0 {
        return Err("unexpected data after NIfTI volume".into());
    }
    Ok(())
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
