//! Compare a homogeneous phantom compartment at multiple inversion times.
use crate::{Error, Sequence};
use std::collections::BTreeSet;

pub const MAX_MEASUREMENTS: usize = 4096;
pub const MAX_TABLE_BYTES: usize = 256 * 1024;

/// Mean magnitude in arbitrary units, measured at a known inversion time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measurement {
    pub ti_ms: f64,
    pub magnitude: f64,
}

impl Measurement {
    /// Read two whitespace-separated numbers per nonblank line, without a header.
    /// Never include raw input text in errors.
    pub fn parse_table(text: &str) -> Result<Vec<Self>, Error> {
        if text.len() > MAX_TABLE_BYTES {
            return Err(Error::Measurements);
        }
        let mut rows = Vec::new();
        for (index, line) in text.lines().enumerate() {
            let mut fields = line.split_whitespace();
            let Some(first) = fields.next() else { continue };
            let error = Error::MeasurementRow(index + 1);
            let ti_ms: f64 = first.parse().map_err(|_| error)?;
            let magnitude: f64 = fields.next().ok_or(error)?.parse().map_err(|_| error)?;
            if fields.next().is_some()
                || !ti_ms.is_finite()
                || ti_ms <= 0.
                || !magnitude.is_finite()
                || magnitude < 0.
            {
                return Err(error);
            }
            if rows.len() == MAX_MEASUREMENTS {
                return Err(Error::Measurements);
            }
            rows.push(Self { ti_ms, magnitude });
        }
        if rows.len() < 2 {
            return Err(Error::Measurements);
        }
        Ok(rows)
    }
}

/// Known phantom and sequence parameters. Only the magnitude scale is fitted.
#[derive(Clone, Copy, Debug)]
pub struct PhantomModel {
    pub t1_ms: f64,
    pub t2_ms: f64,
    pub tr_ms: f64,
    pub te_ms: f64,
    pub inversion_factor: f64,
}

/// Prediction in measurement units, with residual defined as observed minus predicted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prediction {
    pub observed: Measurement,
    pub predicted: f64,
    pub residual: f64,
    pub held_out: bool,
}

/// Errors in measurement units, with equal weight for each observation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Errors {
    pub count: usize,
    pub bias: f64,
    pub mae: f64,
    pub rmse: f64,
}

impl Errors {
    fn summarize(rows: &[Prediction], held_out: bool) -> Self {
        let (mut count, mut bias, mut mae, mut norm) = (0, 0., 0., 0_f64);
        for row in rows.iter().filter(|p| p.held_out == held_out) {
            count += 1;
            bias += row.residual;
            mae += row.residual.abs();
            norm = norm.hypot(row.residual);
        }
        let n = count as f64;
        Self {
            count,
            bias: bias / n,
            mae: mae / n,
            rmse: norm / n.sqrt(),
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Comparison {
    pub scale: f64,
    pub null_ti_ms: Option<f64>,
    pub calibration: Errors,
    pub held_out: Errors,
    /// Same order as the input, including repeated measurements.
    pub samples: Vec<Prediction>,
}

impl PhantomModel {
    /// Fit a single through-origin least-squares scale. All repetitions of a
    /// held-out TI are excluded from calibration. No timing or tissue parameter
    /// is estimated. The scale absorbs density and common acquisition gain.
    pub fn compare(self, data: &[Measurement], hold_out_ms: &[f64]) -> Result<Comparison, Error> {
        if !(2..=MAX_MEASUREMENTS).contains(&data.len()) {
            return Err(Error::Measurements);
        }
        if hold_out_ms.is_empty() || hold_out_ms.len() >= data.len() {
            return Err(Error::Split);
        }
        let held: BTreeSet<_> = hold_out_ms.iter().map(|t| t.to_bits()).collect();
        if held.len() != hold_out_ms.len() {
            return Err(Error::Split);
        }
        let mut unseen = held.clone();
        let mut samples = Vec::with_capacity(data.len());
        let (mut xy, mut xx, mut peak) = (0., 0., 0_f64);
        for &observed in data {
            if !observed.magnitude.is_finite() || observed.magnitude < 0. {
                return Err(Error::Measurements);
            }
            let seq = Sequence::new(self.tr_ms, observed.ti_ms, self.te_ms)?
                .with_inversion_factor(self.inversion_factor)?;
            let x = seq.signal(self.t1_ms, self.t2_ms, 1.)?;
            let key = observed.ti_ms.to_bits();
            let held_out = held.contains(&key);
            if held_out {
                unseen.remove(&key);
            } else {
                peak = peak.max(x);
                xy += x * observed.magnitude;
                xx += x * x;
            }
            samples.push(Prediction {
                observed,
                predicted: x,
                residual: 0.,
                held_out,
            });
        }
        if !unseen.is_empty() || samples.iter().all(|p| p.held_out) {
            return Err(Error::Split);
        }
        // A numerical remnant of the model null cannot calibrate the gain.
        let scale = xy / xx;
        if peak <= 64. * f64::EPSILON || !scale.is_finite() || scale <= 0. {
            return Err(Error::Scale);
        }
        for point in &mut samples {
            point.predicted *= scale;
            point.residual = point.observed.magnitude - point.predicted;
        }
        let calibration = Errors::summarize(&samples, false);
        let held_out = Errors::summarize(&samples, true);
        if !calibration.mae.is_finite()
            || !calibration.rmse.is_finite()
            || !held_out.mae.is_finite()
            || !held_out.rmse.is_finite()
        {
            return Err(Error::Scale);
        }
        let null_ti_ms = Sequence::nulling_with_factor(
            self.tr_ms,
            self.te_ms,
            self.t1_ms,
            self.inversion_factor,
        )
        .ok()
        .map(Sequence::ti_ms);
        Ok(Comparison {
            scale,
            null_ti_ms,
            calibration,
            held_out,
            samples,
        })
    }
}
