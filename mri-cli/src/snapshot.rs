use clap::{Args, ValueEnum};
use mri_nifti::{Result, read, read_frame};
use mri_render::{Plane, Slices, Snapshot};
use std::{
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};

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
    #[command(flatten)]
    options: Options,
}

#[derive(Args)]
#[command(
    after_help = "Bright values use denser characters. X marks any mask coverage. Output has no labels or terminal escape sequences. Redirected output defaults to 80 columns by 40 rows.

Examples
  mri preview scan.nii.gz --plane coronal --slice 32
  mri preview series.nii.gz --frame 0 --grid 2 2 --width 60 --height 24"
)]
pub(super) struct Preview {
    /// Input .nii or .nii.gz file
    input: PathBuf,
    #[command(flatten)]
    options: Options,
    /// Maximum columns (1–512)
    #[arg(long, value_parser=clap::value_parser!(u16).range(1..=512))]
    width: Option<u16>,
    /// Maximum rows (1–256)
    #[arg(long, value_parser=clap::value_parser!(u16).range(1..=256))]
    height: Option<u16>,
}

#[derive(Args)]
struct Options {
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
    /// Overlay a matching 3-D binary mask (orange in PNG, X in text)
    #[arg(long)]
    mask: Option<PathBuf>,
}

impl Options {
    fn render(self, input: &Path) -> Result<mri_render::Raster> {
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
            Some(index) => read_frame(input, index)?,
            None => read(input)?,
        };
        let mask = self.mask.map(read).transpose()?;
        Snapshot {
            plane,
            slices,
            window,
        }
        .render(&image, mask.as_ref())
    }
}

impl Preview {
    pub(super) fn execute(self) -> Result<()> {
        let stdout = io::stdout();
        let (cols, rows) = if stdout.is_terminal() {
            terminal_size::terminal_size()
                .map(|(w, h)| {
                    (
                        w.0.saturating_sub(1).clamp(1, 512),
                        h.0.saturating_sub(1).clamp(1, 256),
                    )
                })
                .unwrap_or((79, 23))
        } else {
            (80, 40)
        };
        let text = self.options.render(&self.input)?.ascii(
            self.width.unwrap_or(cols).into(),
            self.height.unwrap_or(rows).into(),
        )?;
        let mut out = stdout.lock();
        if let Err(error) = out.write_all(text.as_bytes()).and_then(|_| out.flush())
            && error.kind() != io::ErrorKind::BrokenPipe
        {
            return Err(error.into());
        }
        Ok(())
    }
}

impl Command {
    pub(super) fn execute(self) -> Result<()> {
        let mut temp = new_png(&self.output)?;
        self.options
            .render(&self.input)?
            .write_png(temp.as_file_mut())?;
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
