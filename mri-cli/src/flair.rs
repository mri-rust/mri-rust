//! Experimental quantitative-map synthesis using the ideal spin-echo model.
use crate::info::print_json;
use clap::{Args, Subcommand, ValueEnum};
use mri_fake::Contrast;
use mri_flair::Sequence;
use mri_nifti::{Result, read, write};
use serde_json::json;
use std::path::PathBuf;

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
pub(super) struct Timing {
    /// Model repetition time in milliseconds (default 9000)
    #[arg(long)]
    tr_ms: Option<f64>,
    /// Model echo time in milliseconds (default 100)
    #[arg(long)]
    te_ms: Option<f64>,
    /// Explicit inversion time in milliseconds (overrides automatic nulling)
    #[arg(long, conflicts_with = "null_t1_ms")]
    ti_ms: Option<f64>,
    /// Calculate inversion time to null this T1 in milliseconds (default 4000)
    #[arg(long)]
    null_t1_ms: Option<f64>,
}

impl Timing {
    pub(super) fn sequence(&self) -> Result<Sequence> {
        let tr = self.tr_ms.unwrap_or(9000.);
        let te = self.te_ms.unwrap_or(100.);
        Ok(match self.ti_ms {
            Some(ti) => Sequence::new(tr, ti, te)?,
            None => Sequence::nulling(tr, te, self.null_t1_ms.unwrap_or(4000.))?,
        })
    }
}

#[derive(Subcommand)]
pub(super) enum Flair {
    /// Predict one ideal magnitude and print the model timings as JSON
    Signal {
        /// Tissue T1 in milliseconds
        #[arg(long)]
        t1_ms: f64,
        /// Tissue T2 in milliseconds
        #[arg(long)]
        t2_ms: f64,
        /// Relative proton density
        #[arg(long, default_value_t = 1.)]
        pd: f64,
        #[command(flatten)]
        timing: Timing,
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

impl Flair {
    pub(super) fn execute(self) -> Result<()> {
        let (sequence, mut report) = match self {
            Self::Signal {
                t1_ms,
                t2_ms,
                pd,
                timing,
            } => {
                let sequence = timing.sequence()?;
                let signal = sequence.signal(t1_ms, t2_ms, pd)?;
                (
                    sequence,
                    json!({"t1_ms":t1_ms,"t2_ms":t2_ms,"pd":pd,"signal":signal}),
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
        report["ti_ms"] = json!(sequence.ti_ms());
        report["te_ms"] = json!(sequence.te_ms());
        report["model"] = json!("ideal_ir_magnitude");
        print_json(report)
    }
}
