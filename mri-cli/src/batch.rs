//! Emit a record only once the input has passed the requested checks.
use crate::info::{header_json, print_json};
use clap::Args;
use mri_nifti::{Result, read_header, visit_frames};
use mri_process::{ProcessError, RunningStats, WorldLookup, spatial_info};
use mri_render::{ContactSheet, IntensityWindow};
use serde_json::{Value, json};
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Args)]
#[command(
    after_help = "Records use zero-based input order. Failed inputs keep their position and appear as an X in the sheet. Exit status is 1 if any input fails.\n\nUse --world-mm only for images in a common space. No registration is performed.\n\nExamples\n  mri batch *.nii.gz --header-only\n  mri batch a.nii b.nii --world-mm 32 32 16 --sheet scans.png --window 0 120"
)]
pub(super) struct Batch {
    /// One or more .nii or .nii.gz files, processed in argument order
    #[arg(required = true)]
    inputs: Vec<PathBuf>,
    /// Skip voxel statistics and payload integrity checks
    #[arg(long, conflicts_with = "world_mm")]
    header_only: bool,
    /// Include each basename in JSON (may expose identifying information)
    #[arg(long)]
    include_filenames: bool,
    /// Report the nearest voxel and its signal at one RAS point in millimetres
    #[arg(long, num_args=3, value_names=["X","Y","Z"], allow_negative_numbers=true)]
    world_mm: Option<Vec<f64>>,
    /// Write a new axial PNG contact sheet centred on --world-mm (up to 256 inputs)
    #[arg(long, requires = "world_mm", value_name = "OUTPUT.png")]
    sheet: Option<PathBuf>,
    /// Zero-based frame for the sheet only (default 0)
    #[arg(long, requires = "sheet")]
    frame: Option<usize>,
    /// Millimetres per pixel for all 257 × 257 tiles (default 1)
    #[arg(long, requires = "sheet")]
    pixel_mm: Option<f64>,
    /// Shared black and white levels for the sheet (default per-frame range)
    #[arg(long, requires="sheet", num_args=2, value_names=["LOW","HIGH"], allow_negative_numbers=true)]
    window: Option<Vec<f32>>,
}

impl Batch {
    pub(super) fn execute(self) -> Result<()> {
        let world: Option<[f64; 3]> = self
            .world_mm
            .as_deref()
            .map(TryInto::try_into)
            .transpose()?;
        if world.is_some_and(|p| !p.into_iter().all(f64::is_finite)) {
            return Err("world coordinates must be finite".into());
        }
        let mut sheet = if let Some(path) = &self.sheet {
            let window = self
                .window
                .as_ref()
                .map(|v| IntensityWindow::new(v[0], v[1]))
                .transpose()?;
            let sheet = ContactSheet::new(
                self.inputs.len(),
                world.ok_or("sheet needs --world-mm")?,
                self.pixel_mm.unwrap_or(1.),
                window,
            )?;
            Some((sheet, crate::snapshot::new_png(path)?, path))
        } else {
            None
        };
        let mut failures = 0;
        for (index, path) in self.inputs.iter().enumerate() {
            let result = self.check(path, index, world, sheet.as_mut().map(|(grid, _, _)| grid));
            let mut row = match result {
                Ok(mut row) => {
                    row["ok"] = json!(true);
                    row
                }
                Err(err) => {
                    failures += 1;
                    if let Some((grid, _, _)) = &mut sheet {
                        grid.mark_failed(index)?;
                    }
                    json!({"ok":false, "error":err})
                }
            };
            row["index"] = json!(index);
            if self.include_filenames {
                row["filename"] = json!(path.file_name().map(|name| name.to_string_lossy()));
            }
            print_json(row)?;
        }
        if let Some((grid, mut temp, path)) = sheet {
            grid.write_png(temp.as_file_mut())?;
            temp.persist_noclobber(path).map_err(|e| e.error)?;
        }
        if failures != 0 {
            return Err(format!("{failures} of {} batch inputs failed", self.inputs.len()).into());
        }
        Ok(())
    }

    fn check(
        &self,
        path: &Path,
        index: usize,
        world: Option<[f64; 3]>,
        mut sheet: Option<&mut ContactSheet>,
    ) -> std::result::Result<Value, &'static str> {
        let mut stats = RunningStats::default();
        let mut signal = Vec::new();
        let mut voxel = None;
        let frame = self.frame.unwrap_or(0);
        let header = if self.header_only {
            read_header(path)
        } else {
            visit_frames(path, |t, image| {
                if t == 0
                    && let Some(mm) = world
                {
                    voxel = Some(
                        WorldLookup::new(image)?
                            .nearest(mm)?
                            .ok_or(ProcessError::RegionBounds)?,
                    );
                }
                for &sample in image.voxels() {
                    stats.push(sample)?;
                }
                if let Some(ijk) = voxel {
                    signal.push(image.get(ijk).ok_or(ProcessError::RegionBounds)?);
                }
                if t == frame
                    && let Some(grid) = &mut sheet
                {
                    grid.place(index, image)?;
                }
                Ok(())
            })
        }
        .map_err(|e| reason(e.as_ref()))?;
        let mut row = header_json(&header);
        let shape = header.shape[..3].try_into().map_err(|_| "invalid_image")?;
        row["orientation"] = json!(
            spatial_info(&header.geometry, shape)
                .ok()
                .and_then(|s| s.orientation())
        );
        if self.header_only {
            return Ok(row);
        }
        let s = stats.summary().map_err(|_| "invalid_image")?;
        row["stats"] =
            json!({"count":s.count,"min":s.min,"max":s.max,"mean":s.mean,"std_dev":s.std_dev});
        if let Some(mm) = world {
            row["world_mm"] = json!(mm);
            row["voxel"] = json!(voxel);
            row["signal"] = json!(signal);
        }
        if sheet.is_some() {
            if frame >= header.shape.get(3).copied().unwrap_or(1) {
                return Err("frame_out_of_range");
            }
            row["sheet_frame"] = json!(frame);
        }
        Ok(row)
    }
}

// Never forward raw decoder or filesystem messages into batch reports.
fn reason(err: &(dyn std::error::Error + 'static)) -> &'static str {
    if let Some(error) = err.downcast_ref::<io::Error>() {
        return match error.kind() {
            io::ErrorKind::NotFound => "not_found",
            io::ErrorKind::PermissionDenied => "permission_denied",
            _ => "invalid_image",
        };
    }
    match err.downcast_ref::<ProcessError>() {
        Some(ProcessError::RegionBounds) => "outside_image",
        Some(ProcessError::Transform | ProcessError::Units) => "invalid_geometry",
        Some(ProcessError::NonFinite) => "nonfinite",
        _ => "invalid_image",
    }
}
