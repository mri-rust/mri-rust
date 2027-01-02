use super::{Model, model_name};
use crate::info::print_json;
use clap::Args;
use mri_flair::{Errors, MAX_MEASUREMENTS, MAX_TABLE_BYTES, Measurement, PhantomModel};
use mri_nifti::{Result, read, visit_frames};
use serde_json::{Value, json};
use std::{fs::File, io::Read, path::PathBuf};

#[derive(Args)]
#[command(
    group = clap::ArgGroup::new("evaluation").required(true).args(["hold_out_ms", "leave_one_ti_out"]),
    after_help = "Supply a table or magnitude images of one homogeneous compartment with a common intensity scale. All repeats at held-out TIs are excluded from the fit. Residual = observed minus predicted.

Examples
  mri flair compare --table measurements.tsv --leave-one-ti-out --t1-ms 4000 --t2-ms 2000
  mri flair compare series.nii.gz --mask fluid.nii.gz --ti-ms 500,2000,3500 --hold-out-ms 2000 --t1-ms 4000 --t2-ms 2000"
)]
pub(crate) struct Compare {
    /// One or more 3-D or 4-D NIfTI files in measurement order
    #[arg(required_unless_present="table", requires_all=["mask","ti_ms"])]
    images: Vec<PathBuf>,
    /// Headerless text with TI in ms and magnitude separated by whitespace, or - for stdin
    #[arg(long, conflicts_with_all=["images","mask","ti_ms"])]
    table: Option<PathBuf>,
    /// Matching binary 3-D mask for the phantom compartment
    #[arg(long, requires = "images")]
    mask: Option<PathBuf>,
    /// Comma-separated inversion times, one per frame in file order
    #[arg(long, value_delimiter = ',', requires = "images")]
    ti_ms: Vec<f64>,
    /// Comma-separated TIs reserved for evaluation
    #[arg(long, value_delimiter = ',')]
    hold_out_ms: Vec<f64>,
    /// Test each distinct TI in turn, excluding all repeats of that TI from its fit
    #[arg(long)]
    leave_one_ti_out: bool,
    /// Known phantom T1 in milliseconds
    #[arg(long)]
    t1_ms: f64,
    /// Known phantom T2 in milliseconds
    #[arg(long)]
    t2_ms: f64,
    #[command(flatten)]
    model: Model,
}

fn metrics(errors: Errors) -> Value {
    json!({"count":errors.count, "bias":errors.bias, "mae":errors.mae, "rmse":errors.rmse})
}

fn table(input: impl Read) -> Result<Vec<Measurement>> {
    let mut text = String::new();
    input
        .take(MAX_TABLE_BYTES as u64 + 1)
        .read_to_string(&mut text)?;
    if text.len() > MAX_TABLE_BYTES {
        return Err("measurement table exceeds 256 KiB".into());
    }
    Ok(Measurement::parse_table(&text)?)
}

impl Compare {
    fn images(&self) -> Result<(Vec<Measurement>, usize)> {
        if !(2..=MAX_MEASUREMENTS).contains(&self.ti_ms.len()) {
            return Err("provide 2 to 4096 inversion times, one per frame".into());
        }
        let mask = read(self.mask.as_ref().ok_or("missing mask")?)?;
        let mut data = Vec::with_capacity(self.ti_ms.len());
        let mut count = 0;
        let mismatch = "expected one explicit inversion time per image frame";
        for path in &self.images {
            visit_frames(path, |_, image| {
                let &ti_ms = self.ti_ms.get(data.len()).ok_or(mismatch)?;
                let stats = mri_process::region_stats(image, Some(&mask))?;
                if stats.min < 0. {
                    return Err(
                        "expected nonnegative magnitudes throughout the selected compartment"
                            .into(),
                    );
                }
                count = stats.count;
                data.push(Measurement {
                    ti_ms,
                    magnitude: stats.mean,
                });
                Ok(())
            })?;
        }
        if data.len() != self.ti_ms.len() {
            return Err(mismatch.into());
        }
        Ok((data, count))
    }

    pub(super) fn execute(self) -> Result<()> {
        let (data, voxels) = match &self.table {
            Some(path) if path.as_os_str() == "-" => (table(std::io::stdin().lock())?, None),
            Some(path) => (table(File::open(path)?)?, None),
            None => {
                let (rows, count) = self.images()?;
                (rows, Some(count))
            }
        };
        let model = PhantomModel {
            t1_ms: self.t1_ms,
            t2_ms: self.t2_ms,
            tr_ms: self.model.tr(),
            te_ms: self.model.te(),
            inversion_factor: self.model.factor(),
        };
        let mut report = json!({
            "model":model_name(model.inversion_factor), "inversion_factor":model.inversion_factor,
            "t1_ms":model.t1_ms,"t2_ms":model.t2_ms,"tr_ms":model.tr_ms,"te_ms":model.te_ms,
            "mask_voxels":voxels
        });
        let (samples, held_out, null_ti_ms) = if self.leave_one_ti_out {
            let r = model.leave_one_ti_out(&data)?;
            report["method"] = json!("leave_one_ti_out");
            report["folds"] = r.folds.iter().map(|fold| {
                json!({"ti_ms":fold.ti_ms, "scale":fold.scale, "held_out":metrics(fold.held_out)})
            }).collect();
            (r.samples, r.held_out, r.null_ti_ms)
        } else {
            let r = model.compare(&data, &self.hold_out_ms)?;
            report["scale"] = json!(r.scale);
            report["calibration"] = metrics(r.calibration);
            (r.samples, r.held_out, r.null_ti_ms)
        };
        report["null_ti_ms"] = json!(null_ti_ms);
        report["held_out"] = metrics(held_out);
        report["samples"] = samples
            .iter()
            .enumerate()
            .map(|(index, p)| {
                json!({
                    "index":index, "ti_ms":p.observed.ti_ms, "observed":p.observed.magnitude,
                    "predicted":p.predicted, "residual":p.residual, "held_out":p.held_out
                })
            })
            .collect();
        print_json(report)
    }
}
