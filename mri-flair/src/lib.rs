//! Idealized fluid-attenuated inversion recovery (FLAIR) magnitude simulation.
//! For research and synthetic fixtures. No scanner-specific calibration.
//!
//! All times are in milliseconds. The finite-TR model approximates an ideal
//! inversion followed by a spin echo. See the [model and limitations](https://github.com/mri-rust/mri-rust/blob/main/spec/index.md#flair-simulation).
//!
//! ```
//! let sequence = mri_flair::Sequence::nulling(9000., 100., 4000.)?;
//! assert!(sequence.signal(4000., 2000., 1.)? < 1e-12);
//! assert!(sequence.signal(1000., 80., 0.8)? > 0.1);
//! # Ok::<(), mri_flair::Error>(())
//! ```
use mri_core::Volume;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    Timing,
    Relaxation,
    Density,
    Grid,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Timing => "TR, TI and TE must be positive finite milliseconds with TI + TE < TR",
            Self::Relaxation => "expected positive finite T1 and T2 in milliseconds (both zero allowed only for map background)",
            Self::Density => "proton density must be finite and nonnegative",
            Self::Grid => "quantitative maps must have identical dimensions and spatial metadata",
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
        })
    }

    /// Choose TI to null one positive T1 under the finite-TR model.
    pub fn nulling(tr_ms: f64, te_ms: f64, t1_ms: f64) -> Result<Self, Error> {
        if !t1_ms.is_finite() || t1_ms <= 0. {
            return Err(Error::Relaxation);
        }
        // -T1 log((1 + exp(-TR/T1))/2), stable even for long T1.
        let ti_ms = -t1_ms * (0.5 * (-tr_ms / t1_ms).exp_m1()).ln_1p();
        Self::new(tr_ms, ti_ms, te_ms)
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
        if !pd.is_finite() || pd < 0. {
            return Err(Error::Density);
        }
        if !t1_ms.is_finite() || !t2_ms.is_finite() || t1_ms <= 0. || t2_ms <= 0. {
            return Err(Error::Relaxation);
        }
        let recovery = (-self.tr_ms / t1_ms).exp_m1() - 2. * (-self.ti_ms / t1_ms).exp_m1();
        Ok(pd * recovery.abs() * (-self.te_ms / t2_ms).exp())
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
