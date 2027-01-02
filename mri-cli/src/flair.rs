//! Experimental quantitative-map synthesis and inversion recovery curves.
use crate::info::print_json;
use clap::{Args, Subcommand, ValueEnum};
use mri_fake::Contrast;
use mri_flair::Sequence;
use mri_nifti::{Result, read, write};
use serde_json::json;
use std::path::PathBuf;
mod compare;

#[derive(Clone, Copy, ValueEnum)]
pub(super) enum Map {
    /// Longitudinal relaxation time in milliseconds
    T1,
    /// Transverse relaxation time in milliseconds
    T2,
    /// Relative proton density
    Pd,
}

impl From<Map> for Contrast {
    fn from(value: Map) -> Self {
        match value {
            Map::T1 => Self::T1,
            Map::T2 => Self::T2,
            Map::Pd => Self::ProtonDensity,
        }
    }
}

#[derive(Args, Default, PartialEq)]
pub(super) struct Model {
    /// Model repetition time in milliseconds (default 9000)
    #[arg(long)]
    tr_ms: Option<f64>,
    /// Model echo time in milliseconds (default 100)
    #[arg(long)]
    te_ms: Option<f64>,
    /// Fraction of longitudinal magnetization inverted, in (0, 1] (default 1)
    #[arg(long)]
    inversion_factor: Option<f64>,
}

impl Model {
    fn tr(&self) -> f64 {
        self.tr_ms.unwrap_or(9000.)
    }
    fn te(&self) -> f64 {
        self.te_ms.unwrap_or(100.)
    }
    fn factor(&self) -> f64 {
        self.inversion_factor.unwrap_or(1.)
    }

    fn at(&self, ti_ms: f64) -> Result<Sequence> {
        Ok(Sequence::new(self.tr(), ti_ms, self.te())?.with_inversion_factor(self.factor())?)
    }

    fn nulling(&self, t1_ms: f64) -> Result<Sequence> {
        Ok(Sequence::nulling_with_factor(
            self.tr(),
            self.te(),
            t1_ms,
            self.factor(),
        )?)
    }
}

#[derive(Args, Default, PartialEq)]
pub(super) struct Timing {
    #[command(flatten)]
    model: Model,
    /// Explicit inversion time in milliseconds (overrides automatic nulling)
    #[arg(long, conflicts_with = "null_t1_ms")]
    ti_ms: Option<f64>,
    /// Calculate inversion time to null this T1 in milliseconds (default 4000)
    #[arg(long)]
    null_t1_ms: Option<f64>,
}

impl Timing {
    pub(super) fn sequence(&self) -> Result<Sequence> {
        match self.ti_ms {
            Some(ti) => self.model.at(ti),
            None => self.model.nulling(self.null_t1_ms.unwrap_or(4000.)),
        }
    }
}

#[derive(Args)]
pub(super) struct Tissue {
    /// Tissue T1 in milliseconds
    #[arg(long)]
    t1_ms: f64,
    /// Tissue T2 in milliseconds
    #[arg(long)]
    t2_ms: f64,
    /// Relative proton density
    #[arg(long, default_value_t = 1.)]
    pd: f64,
}

#[derive(Subcommand)]
pub(super) enum Flair {
    /// Compare phantom measurements with model predictions at held-out delays
    Compare(compare::Compare),
    /// Predict signed signal and magnitude and print the model timings as JSON
    Signal {
        #[command(flatten)]
        tissue: Tissue,
        #[command(flatten)]
        timing: Timing,
    },
    /// Sample the recovery curve over an inclusive range of inversion times
    #[command(
        after_help = "Example\n  mri flair sweep --t1-ms 4000 --t2-ms 2000 --inversion-factor 0.8 --range-ms 500 4000 --samples 71\n\nThe analytic null can lie between samples or outside the chosen range."
    )]
    Sweep {
        #[command(flatten)]
        tissue: Tissue,
        #[command(flatten)]
        model: Model,
        /// First and last inversion times in milliseconds
        #[arg(long, num_args=2, value_names=["START","END"], default_values=["500","4000"])]
        range_ms: Vec<f64>,
        /// Number of evenly spaced points, from 2 to 4096
        #[arg(long, default_value_t = 351)]
        samples: usize,
    },
    /// Synthesize a 3-D magnitude image from aligned quantitative maps
    #[command(
        after_help = "Supply relaxation maps in milliseconds, not weighted scans. Both times zero denote background with zero density. No registration or intensity normalization is applied. For simulation only."
    )]
    Synthesize {
        /// New .nii or .nii.gz file
        output: PathBuf,
        /// Quantitative T1 map in milliseconds
        #[arg(long)]
        t1: PathBuf,
        /// Quantitative T2 map in milliseconds
        #[arg(long)]
        t2: PathBuf,
        /// Relative proton-density map (default unit density in tissue)
        #[arg(long)]
        pd: Option<PathBuf>,
        #[command(flatten)]
        timing: Timing,
        /// Print the model timings as JSON after saving the volume
        #[arg(long)]
        report: bool,
    },
}

fn model_name(factor: f64) -> &'static str {
    if factor == 1. {
        "ideal_ir_magnitude"
    } else {
        "partial_ir_magnitude"
    }
}

impl Flair {
    pub(super) fn execute(self) -> Result<()> {
        let sweep = matches!(self, Self::Sweep { .. });
        let (sequence, mut report) = match self {
            Self::Compare(command) => return command.execute(),
            Self::Signal {
                tissue: Tissue { t1_ms, t2_ms, pd },
                timing,
            } => {
                let sequence = timing.sequence()?;
                let signed = sequence.signed_signal(t1_ms, t2_ms, pd)?;
                (
                    sequence,
                    json!({"t1_ms":t1_ms,"t2_ms":t2_ms,"pd":pd,"signal":signed.abs(),"signed_signal":signed}),
                )
            }
            Self::Sweep {
                tissue: Tissue { t1_ms, t2_ms, pd },
                model,
                range_ms,
                samples,
            } => {
                let sequence = model.at(range_ms[0])?;
                let curve = sequence.sweep(range_ms[1], samples, t1_ms, t2_ms, pd)?;
                let null_time = model
                    .nulling(t1_ms)
                    .ok()
                    .filter(|_| pd > 0.)
                    .map(Sequence::ti_ms);
                let points: Vec<_> = curve.iter().map(|point| json!({
                    "ti_ms":point.ti_ms, "signed_signal":point.signed_signal, "signal":point.signed_signal.abs()
                })).collect();
                (
                    sequence,
                    json!({
                        "t1_ms":t1_ms,"t2_ms":t2_ms,"pd":pd,"range_ms":range_ms,
                        "null_ti_ms":null_time, "null_in_range":null_time.is_some_and(|t| (range_ms[0]..=range_ms[1]).contains(&t)),
                        "samples":points
                    }),
                )
            }
            Self::Synthesize {
                output,
                t1,
                t2,
                pd,
                timing,
                report,
            } => {
                let sequence = timing.sequence()?;
                let t1 = read(t1)?;
                let t2 = read(t2)?;
                let pd = pd.map(read).transpose()?;
                let image = sequence.synthesize(&t1, &t2, pd.as_ref())?;
                write(output, &image)?;
                if !report {
                    return Ok(());
                }
                (
                    sequence,
                    json!({"shape":image.shape(),"pd_map":pd.is_some()}),
                )
            }
        };
        report["tr_ms"] = json!(sequence.tr_ms());
        if !sweep {
            report["ti_ms"] = json!(sequence.ti_ms());
        }
        report["te_ms"] = json!(sequence.te_ms());
        report["inversion_factor"] = json!(sequence.inversion_factor());
        report["model"] = json!(model_name(sequence.inversion_factor()));
        print_json(report)
    }
}
