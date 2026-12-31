//! Read and write single-file NIfTI-1 MRI volumes.
//!
//! Both operations use the filename suffix to select compression. Output is
//! float32 with the original spatial calibration and no free-text fields.
use flate2::read::GzDecoder;
use mri_core::{Geometry, Volume, voxel_count};
use ndarray::{ArrayView3, ShapeBuilder};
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
    let path = path.as_ref();
    let compressed = suffix(path)? == ".nii.gz";
    let file = BufReader::new(File::open(path)?);
    if compressed {
        decode(GzDecoder::new(file))
    } else {
        decode(file)
    }
}

fn decode(mut input: impl Read) -> Result<Volume> {
    let h = NiftiHeader::from_reader(&mut input)?;
    if h.sizeof_hdr != 348 || h.magic != *b"n+1\0" || h.dim[0] != 3 {
        return Err("expected a single-file 3-D NIfTI-1 volume".into());
    }
    let shape = [h.dim[1], h.dim[2], h.dim[3]].map(usize::from);
    voxel_count(shape)?;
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
    let skip = h.vox_offset as u64 - 348;
    if io::copy(&mut input.by_ref().take(skip), &mut io::sink())? != skip {
        return Err("truncated NIfTI header".into());
    }
    let raw = InMemNiftiVolume::from_reader(&mut input, &h)?;
    // Reach the gzip trailer so a checksum failure is reported to the caller.
    if input.read(&mut [0])? != 0 {
        return Err("unexpected data after NIfTI volume".into());
    }
    let (values, _) = raw.into_ndarray::<f32>()?.into_raw_vec_and_offset();
    let mut volume = Volume::new(shape, values)?;
    volume.geometry = Geometry {
        spacing: [h.pixdim[1], h.pixdim[2], h.pixdim[3]],
        units: h.xyzt_units & 7,
        qform_code: h.qform_code,
        qfac: h.pixdim[0],
        quaternion: [h.quatern_b, h.quatern_c, h.quatern_d],
        offset: [h.quatern_x, h.quatern_y, h.quatern_z],
        sform_code: h.sform_code,
        affine: [h.srow_x, h.srow_y, h.srow_z],
    };
    Ok(volume)
}

/// Write a new image. Refuse to replace any existing path, including the input.
pub fn write(path: impl AsRef<Path>, volume: &Volume) -> Result<()> {
    let path = path.as_ref();
    let ext = suffix(path)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temp = tempfile::Builder::new().suffix(ext).tempfile_in(parent)?;
    let g = &volume.geometry;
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
    let data = ArrayView3::from_shape(volume.shape().f(), volume.voxels())?;
    WriterOptions::new(temp.path())
        .reference_header(&header)
        .write_nifti(&data)?;
    if ext == ".nii" && temp.as_file().metadata()?.len() != 352 + volume.voxels().len() as u64 * 4 {
        return Err("incomplete NIfTI write".into());
    }
    temp.persist_noclobber(path).map_err(|err| err.error)?;
    Ok(())
}
