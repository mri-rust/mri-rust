//! Fluid-attenuated inversion recovery (FLAIR) simulation.
//! For research and synthetic fixtures. No scanner-specific calibration.
//!
//! All times are in milliseconds. The finite-TR model supports ideal and partial
//! inversion followed by a spin echo. See the [model and limitations](https://github.com/mri-rust/mri-rust/blob/main/spec/index.md#flair-simulation).
//!
//! ```
//! let sequence = mri_flair::Sequence::nulling(9000., 100., 4000.)?;
//! assert!(sequence.signal(4000., 2000., 1.)? < 1e-12);
//! assert!(sequence.signal(1000., 80., 0.8)? > 0.1);
//! # Ok::<(), mri_flair::Error>(())
//! ```
use mri_core::Volume;
mod compare;
pub use compare::{
    Comparison, CrossValidation, Errors, Fold, MAX_MEASUREMENTS, MAX_TABLE_BYTES, Measurement,
    PhantomModel, Prediction,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    Timing,
    Relaxation,
    Density,
    Grid,
    InversionFactor,
    Sweep,
    Measurements,
    MeasurementRow(usize),
    Split,
    DistinctDelays,
    Scale,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Timing => "TR, TI and TE must be positive finite milliseconds with TI + TE < TR",
            Self::Relaxation => "expected positive finite T1 and T2 in milliseconds (both zero allowed only for map background)",
            Self::Density => "proton density must be finite and nonnegative",
            Self::Grid => "quantitative maps must have identical dimensions and spatial metadata",
            Self::InversionFactor => "inversion factor must be finite and in (0, 1]",
            Self::Sweep => "sweep needs 2 to 4096 samples and increasing, distinct inversion times",
            Self::Measurements => "expected 2 to 4096 finite, nonnegative magnitudes with one valid TI per measurement",
            Self::MeasurementRow(line) => return write!(f, "invalid measurement on line {line}, expected TI in ms and a nonnegative magnitude"),
            Self::Split => "hold out distinct delays present in the data and leave at least one delay for calibration",
            Self::DistinctDelays => "leave-one-TI-out comparison needs at least two distinct inversion times",
            Self::Scale => "cannot fit a positive finite scale, check calibration magnitudes and choose delays away from the null",
        })
    }
}
impl std::error::Error for Error {}

/// A validated inversion-recovery sequence. All times are in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sequence {
    tr_ms: f64,
    ti_ms: f64,
    te_ms: f64,
    factor: f64,
}

/// A point on a signed inversion recovery curve, before magnitude reconstruction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub ti_ms: f64,
    pub signed_signal: f64,
}

fn validate_factor(factor: f64) -> Result<(), Error> {
    if factor > 0. && factor <= 1. {
        Ok(())
    } else {
        Err(Error::InversionFactor)
    }
}

impl Sequence {
    /// Set repetition, inversion and echo times explicitly.
    pub fn new(tr_ms: f64, ti_ms: f64, te_ms: f64) -> Result<Self, Error> {
        if ![tr_ms, ti_ms, te_ms]
            .into_iter()
            .all(|x| x.is_finite() && x > 0.)
            || ti_ms + te_ms >= tr_ms
        {
            return Err(Error::Timing);
        }
        Ok(Self {
            tr_ms,
            ti_ms,
            te_ms,
            factor: 1.,
        })
    }

    /// Keep TI fixed and apply Mz(after) = -factor × Mz(before).
    /// A factor of 1 is perfect inversion. Zero would be saturation.
    pub fn with_inversion_factor(self, factor: f64) -> Result<Self, Error> {
        validate_factor(factor)?;
        Ok(Self { factor, ..self })
    }

    /// Choose TI to null one positive T1 under the finite-TR model.
    pub fn nulling(tr_ms: f64, te_ms: f64, t1_ms: f64) -> Result<Self, Error> {
        Self::nulling_with_factor(tr_ms, te_ms, t1_ms, 1.)
    }

    /// Calculate a new TI for a spatially uniform inversion factor in (0, 1].
    pub fn nulling_with_factor(
        tr_ms: f64,
        te_ms: f64,
        t1_ms: f64,
        factor: f64,
    ) -> Result<Self, Error> {
        validate_factor(factor)?;
        if !t1_ms.is_finite() || t1_ms <= 0. {
            return Err(Error::Relaxation);
        }
        // Stable for long T1 and weak inversion.
        let ti_ms = -t1_ms * (factor / (1. + factor) * (-tr_ms / t1_ms).exp_m1()).ln_1p();
        Self::new(tr_ms, ti_ms, te_ms)?.with_inversion_factor(factor)
    }

    pub fn inversion_factor(self) -> f64 {
        self.factor
    }
    pub fn tr_ms(self) -> f64 {
        self.tr_ms
    }
    pub fn ti_ms(self) -> f64 {
        self.ti_ms
    }
    pub fn te_ms(self) -> f64 {
        self.te_ms
    }

    /// Magnitude in proton-density units. T1 and T2 must be positive.
    pub fn signal(self, t1_ms: f64, t2_ms: f64, pd: f64) -> Result<f64, Error> {
        Ok(self.signed_signal(t1_ms, t2_ms, pd)?.abs())
    }

    /// Signed echo signal. A negative value precedes the model's zero crossing.
    pub fn signed_signal(self, t1_ms: f64, t2_ms: f64, pd: f64) -> Result<f64, Error> {
        if !pd.is_finite() || pd < 0. {
            return Err(Error::Density);
        }
        if !t1_ms.is_finite() || !t2_ms.is_finite() || t1_ms <= 0. || t2_ms <= 0. {
            return Err(Error::Relaxation);
        }
        let recovery = self.factor * (-self.tr_ms / t1_ms).exp_m1()
            - (1. + self.factor) * (-self.ti_ms / t1_ms).exp_m1();
        Ok(pd * recovery.clamp(-1., 1.) * (-self.te_ms / t2_ms).exp())
    }

    /// Sample from this sequence's TI through `end_ms` inclusive. All
    /// other settings stay fixed. The grid need not contain the exact null.
    pub fn sweep(
        self,
        end_ms: f64,
        samples: usize,
        t1_ms: f64,
        t2_ms: f64,
        pd: f64,
    ) -> Result<Vec<Sample>, Error> {
        Self::new(self.tr_ms, end_ms, self.te_ms)?;
        if !(2..=4096).contains(&samples) || end_ms <= self.ti_ms {
            return Err(Error::Sweep);
        }
        let mut curve = Vec::with_capacity(samples);
        let mut previous = 0.;
        for index in 0..samples {
            let ti_ms = if index + 1 == samples {
                end_ms
            } else {
                self.ti_ms + (end_ms - self.ti_ms) * (index as f64 / (samples - 1) as f64)
            };
            if ti_ms <= previous || ti_ms > end_ms {
                return Err(Error::Sweep);
            }
            let point = Self { ti_ms, ..self };
            curve.push(Sample {
                ti_ms,
                signed_signal: point.signed_signal(t1_ms, t2_ms, pd)?,
            });
            previous = ti_ms;
        }
        Ok(curve)
    }

    /// Synthesize a 3-D magnitude image from co-registered quantitative
    /// maps. A missing density map means unit density in tissue. Both
    /// relaxation times zero denote background with zero density.
    pub fn synthesize(
        self,
        t1: &Volume,
        t2: &Volume,
        pd: Option<&Volume>,
    ) -> Result<Volume, Error> {
        for map in std::iter::once(t2).chain(pd) {
            if map.shape() != t1.shape() || map.geometry != t1.geometry {
                return Err(Error::Grid);
            }
        }
        let mut output = t1.clone();
        for (i, dst) in output.voxels_mut().iter_mut().enumerate() {
            let a = f64::from(*dst);
            let b = f64::from(t2.voxels()[i]);
            let density = pd.map(|map| f64::from(map.voxels()[i]));
            if a == 0. && b == 0. && density.unwrap_or(0.) == 0. {
                *dst = 0.;
            } else {
                *dst = self.signal(a, b, density.unwrap_or(1.))? as f32;
            }
        }
        Ok(output)
    }
}
