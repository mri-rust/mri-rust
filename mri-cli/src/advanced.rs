use clap::{Args, Subcommand, ValueEnum};
use mri_nifti::{Result, read, read_frame, read_series, visit_series, write, write_series};
use mri_process::{self as process, Interpolation};
use std::{
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum Method {
    Nearest,
    Linear,
}

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum Statistic {
    Mean,
    StdDev,
    Min,
    Max,
}

#[derive(Args)]
pub(super) struct Gradients {
    /// FSL b-value row, validated alongside --bvecs
    #[arg(long, requires = "bvecs")]
    bvals: Option<PathBuf>,
    /// FSL b-vector table, three rows in frame order
    #[arg(long, requires = "bvals")]
    bvecs: Option<PathBuf>,
}

impl Gradients {
    fn validate(self, frames: usize) -> Result<Option<Vec<process::Gradient>>> {
        fn text(path: &Path) -> Result<String> {
            let mut s = String::new();
            std::fs::File::open(path)?
                .take(4_194_305)
                .read_to_string(&mut s)?;
            if s.len() > 4_194_304 {
                return Err("gradient table exceeds 4 MiB".into());
            }
            Ok(s)
        }
        match (self.bvals, self.bvecs) {
            (Some(b), Some(v)) => Ok(Some(process::gradients(&text(&b)?, &text(&v)?, frames)?)),
            (None, None) => Ok(None),
            _ => Err("supply both --bvals and --bvecs".into()),
        }
    }
}

#[derive(Subcommand)]
pub(super) enum Advanced {
    /// Correct multiplicative bias with a multilevel N4 fit
    BiasCorrect {
        input: PathBuf,
        output: PathBuf,
        /// Positive-valued fitting region in a binary mask (default: all positive samples)
        #[arg(long)]
        mask: Option<PathBuf>,
        /// Save the multiplicative field instead of the corrected volume
        #[arg(long)]
        field_only: bool,
    },
    /// Filter six-connected binary components, then optionally close gaps
    #[command(group(clap::ArgGroup::new("operation")
        .args(["min_voxels","largest","close_mm"]).required(true).multiple(true)))]
    CleanMask {
        input: PathBuf,
        output: PathBuf,
        /// Remove components below this voxel count
        #[arg(long)]
        min_voxels: Option<usize>,
        /// Retain only the largest qualifying component
        #[arg(long)]
        largest: bool,
        /// Close with a ball of this radius in millimetres
        #[arg(long)]
        close_mm: Option<f64>,
    },
    /// Sample on a reference grid in world coordinates (assumes prior alignment)
    Resample {
        input: PathBuf,
        output: PathBuf,
        /// Image defining the destination geometry and dimensions
        #[arg(long)]
        reference: PathBuf,
        /// Choose nearest for labels or linear for continuous intensities
        #[arg(long, value_enum)]
        method: Method,
    },
    /// Extract a zero-based frame from a 4-D file
    Frame {
        input: PathBuf,
        output: PathBuf,
        #[arg(long)]
        index: usize,
    },
    /// Reduce a 4-D series to one 3-D image, one frame at a time
    #[command(
        after_help = "All frames contribute equally. Use aligned frames. No motion correction is performed. Standard deviation uses the population denominator.

Example
  mri temporal moving.nii.gz variability.nii.gz --stat std-dev"
    )]
    Temporal {
        /// Input 4-D .nii or .nii.gz
        input: PathBuf,
        /// New 3-D float32 image on the input grid
        output: PathBuf,
        /// Statistic to calculate across frames at each voxel
        #[arg(long, value_enum, default_value = "mean")]
        stat: Statistic,
    },
    /// Stream a 4-D series and optionally report a voxel signal
    SeriesInfo {
        input: PathBuf,
        /// Print one JSON object for scripts
        #[arg(long)]
        json: bool,
        /// Zero-based voxel indices in x, y, z order
        #[arg(long,num_args=3,value_names=["X","Y","Z"])]
        voxel: Option<Vec<usize>>,
        #[command(flatten)]
        gradients: Gradients,
    },
    /// Experimental MP-PCA for raw diffusion series before interpolation or smoothing
    Denoise {
        input: PathBuf,
        output: PathBuf,
        /// Odd cubic patch width (3–11), with more samples than frames
        #[arg(long, default_value_t = 5)]
        patch: usize,
        /// Write the 3-D estimated noise standard deviation instead
        #[arg(long)]
        noise_only: bool,
        #[command(flatten)]
        gradients: Gradients,
    },
}

impl Advanced {
    pub(super) fn execute(self) -> Result<()> {
        match self {
            Self::BiasCorrect {
                input,
                output,
                mask,
                field_only,
            } => {
                let image = read(input)?;
                let mask = mask.map(read).transpose()?;
                let field = process::n4_field(&image, mask.as_ref())?;
                if field_only {
                    write(output, &field)
                } else {
                    write(output, &process::correct_bias(&image, &field)?)
                }
            }
            Self::CleanMask {
                input,
                output,
                min_voxels,
                largest,
                close_mm,
            } => {
                let mut mask = read(input)?;
                if largest || min_voxels.is_some() {
                    process::filter_components(&mut mask, min_voxels.unwrap_or(1), largest)?;
                }
                if let Some(r) = close_mm {
                    process::close_mask(&mut mask, r)?;
                }
                write(output, &mask)
            }
            Self::Resample {
                input,
                output,
                reference,
                method,
            } => {
                let method = match method {
                    Method::Nearest => Interpolation::Nearest,
                    Method::Linear => Interpolation::Linear,
                };
                write(
                    output,
                    &process::resample(&read(input)?, &read(reference)?, method)?,
                )
            }
            Self::Frame {
                input,
                output,
                index,
            } => write(output, &read_frame(input, index)?),
            Self::Temporal {
                input,
                output,
                stat,
            } => {
                use process::{TemporalMap, TemporalStatistic};
                let statistic = match stat {
                    Statistic::Mean => TemporalStatistic::Mean,
                    Statistic::StdDev => TemporalStatistic::StdDev,
                    Statistic::Min => TemporalStatistic::Min,
                    Statistic::Max => TemporalStatistic::Max,
                };
                let mut map: Option<TemporalMap> = None;
                visit_series(input, |_, frame| {
                    match &mut map {
                        Some(state) => state.push(frame)?,
                        None => map = Some(TemporalMap::new(statistic, frame)?),
                    }
                    Ok(())
                })?;
                write(output, &map.ok_or("expected a series frame")?.finish())
            }
            Self::SeriesInfo {
                input,
                json,
                voxel,
                gradients,
            } => {
                let voxel: Option<[usize; 3]> =
                    voxel.as_deref().map(TryInto::try_into).transpose()?;
                let mut signal = Vec::new();
                let header = visit_series(input, |_, image| {
                    if let Some(point) = voxel {
                        signal.push(image.get(point).ok_or("voxel index out of range")?);
                    }
                    if !image.voxels().iter().all(|v| v.is_finite()) {
                        return Err(process::ProcessError::NonFinite.into());
                    }
                    Ok(())
                })?;
                let [x, y, z, n]: [usize; 4] = header.shape.as_slice().try_into()?;
                let table = gradients.validate(n)?;
                let timing = header.timing.ok_or("expected 4-D timing metadata")?;
                let units = crate::info::temporal_units(timing.units);
                let mut report = if json {
                    serde_json::json!({"shape":header.shape, "timing":{
                        "step": timing.step, "offset":timing.offset,"units":units
                    }})
                } else {
                    println!(
                        "shape: {x} × {y} × {z} × {n}\nstep: {} {units}\noffset: {} {units}",
                        timing.step, timing.offset
                    );
                    serde_json::Value::Null
                };
                if let Some(g) = table {
                    let low = g.iter().filter(|a| a.b_value <= 50.).count();
                    if json {
                        report["gradients"] = g.len().into();
                        report["low_b_frames"] = low.into();
                    } else {
                        println!("gradients: {}\nlow_b_frames: {low}", g.len());
                    }
                }
                if let Some(voxel) = voxel {
                    let process::SignalStats {
                        mean,
                        std_dev: sd,
                        tsnr,
                        ..
                    } = process::signal_stats(&signal)?;
                    if json {
                        report["voxel"] = serde_json::json!(voxel);
                        report["signal"] = serde_json::json!(signal);
                        report["mean"] = mean.into();
                        report["std_dev"] = sd.into();
                        report["tsnr"] = serde_json::json!(tsnr);
                    } else {
                        println!("signal: {signal:?}\nmean: {mean}\nstd_dev: {sd}");
                        match tsnr {
                            Some(value) => println!("tsnr: {value}"),
                            None => println!("tsnr: undefined"),
                        }
                    }
                }
                if json {
                    return crate::info::print_json(report);
                }
                Ok(())
            }
            Self::Denoise {
                input,
                output,
                patch,
                noise_only,
                gradients,
            } => {
                let input = read_series(input)?;
                gradients.validate(input.shape()[3])?;
                let result = process::denoise(&input, patch)?;
                if noise_only {
                    write(output, &result.noise)
                } else {
                    write_series(output, &result.series)
                }
            }
        }
    }
}
