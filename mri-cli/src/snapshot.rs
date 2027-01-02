use clap::{Args, ValueEnum};
use mri_nifti::{Result, read, read_frame};
use mri_render::{Plane, Slices, Snapshot};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, ValueEnum)]
enum View {
    Axial,
    Coronal,
    Sagittal,
    I,
    J,
    K,
}

#[derive(Args)]
#[command(
    after_help = "Anatomical views require axis-aligned images. Screen right is R for axial and coronal, A for sagittal. Native views i, j, k follow stored indices.\n\nExamples\n  mri snapshot scan.nii.gz slice.png --plane coronal --slice 32\n  mri snapshot series.nii.gz grid.png --frame 0 --grid 4 3 --window 0 100"
)]
pub(super) struct Command {
    /// Input .nii or .nii.gz file
    input: PathBuf,
    /// New .png file
    output: PathBuf,
    /// Anatomical plane or native axis held constant
    #[arg(long, value_enum, default_value = "axial")]
    plane: View,
    /// Zero-based index along the original slice axis (default: middle)
    #[arg(long, conflicts_with = "grid")]
    slice: Option<usize>,
    /// Tile evenly spaced slices in increasing source index order
    #[arg(long, num_args=2, value_names=["COLUMNS","ROWS"])]
    grid: Option<Vec<usize>>,
    /// Intensities mapped to black and white (default: full volume range)
    #[arg(long, num_args=2, value_names=["LOW","HIGH"], allow_negative_numbers=true)]
    window: Option<Vec<f32>>,
    /// Zero-based frame index, required for 4-D input
    #[arg(long)]
    frame: Option<usize>,
    /// Tint a matching 3-D binary mask orange
    #[arg(long)]
    mask: Option<PathBuf>,
}

impl Command {
    pub(super) fn execute(self) -> Result<()> {
        let mut temp = new_png(&self.output)?;
        let plane = match self.plane {
            View::Axial => Plane::Axial,
            View::Coronal => Plane::Coronal,
            View::Sagittal => Plane::Sagittal,
            View::I => Plane::I,
            View::J => Plane::J,
            View::K => Plane::K,
        };
        let slices = match (self.slice, self.grid.as_deref()) {
            (Some(i), None) => Slices::Index(i),
            (None, Some(&[columns, rows])) => Slices::Grid { columns, rows },
            (None, None) => Slices::Middle,
            _ => return Err("choose one slice or a grid of columns and rows".into()),
        };
        let window = self.window.as_deref().map(TryInto::try_into).transpose()?;
        let image = match self.frame {
            Some(index) => read_frame(self.input, index)?,
            None => read(self.input)?,
        };
        let mask = self.mask.map(read).transpose()?;
        let preview = Snapshot {
            plane,
            slices,
            window,
        }
        .render(&image, mask.as_ref())?;
        preview.write_png(temp.as_file_mut())?;
        temp.persist_noclobber(self.output).map_err(|e| e.error)?;
        Ok(())
    }
}

pub(super) fn new_png(output: &Path) -> Result<tempfile::NamedTempFile> {
    if output.extension().is_none_or(|s| s != "png") {
        return Err("expected a .png output path".into());
    }
    if output.try_exists()? {
        return Err("PNG output already exists".into());
    }
    let dir = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    Ok(tempfile::NamedTempFile::new_in(dir)?)
}
