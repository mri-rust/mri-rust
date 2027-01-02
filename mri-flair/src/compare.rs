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
    fn summarize<'a>(rows: impl Iterator<Item = &'a Prediction>) -> Result<Self, Error> {
        let (mut count, mut bias, mut mae, mut norm) = (0, 0., 0., 0_f64);
        for row in rows {
            count += 1;
            bias += row.residual;
            mae += row.residual.abs();
            norm = norm.hypot(row.residual);
        }
        let n = count as f64;
        if !mae.is_finite() || !norm.is_finite() {
            return Err(Error::Scale);
        }
        Ok(Self {
            count,
            bias: bias / n,
            mae: mae / n,
            rmse: norm / n.sqrt(),
        })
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

/// Scale fitted without any observation at this TI, and errors for that TI only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fold {
    pub ti_ms: f64,
    pub scale: f64,
    pub held_out: Errors,
}

#[derive(Debug, PartialEq)]
pub struct CrossValidation {
    pub null_ti_ms: Option<f64>,
    /// One fold per distinct inversion time in increasing order.
    pub folds: Vec<Fold>,
    /// Pooled errors with equal weight for each observation, including repeats.
    pub held_out: Errors,
    /// Each observation is predicted exactly once, in input order.
    pub samples: Vec<Prediction>,
}

#[derive(Clone, Copy, Default)]
struct Fit {
    xy: f64,
    xx: f64,
    peak: f64,
}

impl Fit {
    fn merge(self, other: Self) -> Self {
        Self {
            xy: self.xy + other.xy,
            xx: self.xx + other.xx,
            peak: self.peak.max(other.peak),
        }
    }

    fn scale(self) -> Result<f64, Error> {
        // A numerical remnant of the model null cannot calibrate the gain.
        let scale = self.xy / self.xx;
        if self.peak <= 64. * f64::EPSILON || !scale.is_finite() || scale <= 0. {
            return Err(Error::Scale);
        }
        Ok(scale)
    }
}

impl Prediction {
    fn unit_fit(&self) -> Fit {
        let x = self.predicted;
        Fit {
            xy: x * self.observed.magnitude,
            xx: x * x,
            peak: x,
        }
    }

    fn apply_scale(&mut self, scale: f64) {
        self.predicted *= scale;
        self.residual = self.observed.magnitude - self.predicted;
    }
}

impl PhantomModel {
    fn null_ti_ms(self) -> Option<f64> {
        Sequence::nulling_with_factor(self.tr_ms, self.te_ms, self.t1_ms, self.inversion_factor)
            .ok()
            .map(Sequence::ti_ms)
    }

    fn prepare(self, data: &[Measurement]) -> Result<Vec<Prediction>, Error> {
        if !(2..=MAX_MEASUREMENTS).contains(&data.len()) {
            return Err(Error::Measurements);
        }
        data.iter()
            .map(|&observed| {
                if !observed.magnitude.is_finite() || observed.magnitude < 0. {
                    return Err(Error::Measurements);
                }
                let seq = Sequence::new(self.tr_ms, observed.ti_ms, self.te_ms)?
                    .with_inversion_factor(self.inversion_factor)?;
                Ok(Prediction {
                    observed,
                    predicted: seq.signal(self.t1_ms, self.t2_ms, 1.)?,
                    residual: 0.,
                    held_out: true,
                })
            })
            .collect()
    }

    /// Fit a separate scale for each distinct TI, excluding all its repetitions.
    /// Returns an error if any fold has no informative calibration signal.
    pub fn leave_one_ti_out(self, data: &[Measurement]) -> Result<CrossValidation, Error> {
        let mut samples = self.prepare(data)?;
        let mut indices: Vec<_> = (0..data.len()).collect();
        // Validated TIs are finite and positive, so bit order is numeric order.
        indices.sort_by_key(|&i| data[i].ti_ms.to_bits());
        let groups: Vec<_> = indices
            .chunk_by(|&i, &j| data[i].ti_ms == data[j].ti_ms)
            .collect();
        if groups.len() < 2 {
            return Err(Error::DistinctDelays);
        }

        // Combine disjoint prefixes and suffixes. Subtracting a large held-out
        // observation from a global sum could erase the calibration signal.
        let fits: Vec<_> = groups
            .iter()
            .map(|group| {
                group
                    .iter()
                    .map(|&i| samples[i].unit_fit())
                    .fold(Fit::default(), Fit::merge)
            })
            .collect();
        let mut suffix = vec![Fit::default(); fits.len() + 1];
        for i in (1..fits.len()).rev() {
            suffix[i] = fits[i].merge(suffix[i + 1]);
        }
        let mut prefix = Fit::default();
        let mut folds = Vec::with_capacity(groups.len());
        for (i, group) in groups.into_iter().enumerate() {
            let scale = prefix.merge(suffix[i + 1]).scale()?;
            for &index in group {
                samples[index].apply_scale(scale);
            }
            folds.push(Fold {
                ti_ms: data[group[0]].ti_ms,
                scale,
                held_out: Errors::summarize(group.iter().map(|&index| &samples[index]))?,
            });
            prefix = prefix.merge(fits[i]);
        }
        Ok(CrossValidation {
            null_ti_ms: self.null_ti_ms(),
            folds,
            held_out: Errors::summarize(samples.iter())?,
            samples,
        })
    }

    /// Fit a single through-origin least-squares scale. All repetitions of a
    /// held-out TI are excluded from calibration. No timing or tissue parameter
    /// is estimated. The scale absorbs density and common acquisition gain.
    pub fn compare(self, data: &[Measurement], hold_out_ms: &[f64]) -> Result<Comparison, Error> {
        let mut samples = self.prepare(data)?;
        if hold_out_ms.is_empty() || hold_out_ms.len() >= data.len() {
            return Err(Error::Split);
        }
        let held: BTreeSet<_> = hold_out_ms.iter().map(|t| t.to_bits()).collect();
        if held.len() != hold_out_ms.len() {
            return Err(Error::Split);
        }
        let mut unseen = held.clone();
        let mut fit = Fit::default();
        for point in &mut samples {
            let key = point.observed.ti_ms.to_bits();
            point.held_out = held.contains(&key);
            if point.held_out {
                unseen.remove(&key);
            } else {
                fit = fit.merge(point.unit_fit());
            }
        }
        if !unseen.is_empty() || samples.iter().all(|p| p.held_out) {
            return Err(Error::Split);
        }
        let scale = fit.scale()?;
        for point in &mut samples {
            point.apply_scale(scale);
        }
        Ok(Comparison {
            scale,
            null_ti_ms: self.null_ti_ms(),
            calibration: Errors::summarize(samples.iter().filter(|p| !p.held_out))?,
            held_out: Errors::summarize(samples.iter().filter(|p| p.held_out))?,
            samples,
        })
    }
}
