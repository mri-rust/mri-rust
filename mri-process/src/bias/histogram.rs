//! Estimate a conditional mean of the latent log intensity from the
//! selected histogram. Zero padding keeps opposite tails apart.
use crate::ProcessError;
use rustfft::{FftPlanner, num_complex::Complex64};

const BINS: usize = 200;
const PAD: usize = 512;
const START: usize = (PAD - BINS) / 2;

pub(super) struct Mapping {
    min: f64,
    step: f64,
    residuals: [f64; BINS],
}

fn bin(x: f64) -> (usize, f64) {
    let x = x.clamp(0., (BINS - 1) as f64);
    let i = (x as usize).min(BINS - 2);
    (i, x - i as f64)
}

impl Mapping {
    pub(super) fn residual(&self, v: f64) -> f64 {
        let (i, t) = bin((v - self.min) / self.step);
        (1. - t) * self.residuals[i] + t * self.residuals[i + 1]
    }
}

pub(super) fn sharpen(log: &[f64], mask: &[bool]) -> Result<Option<Mapping>, ProcessError> {
    let samples = || {
        log.iter()
            .zip(mask)
            .filter_map(|(&v, &keep)| keep.then_some(v))
    };
    let (min, max) = samples().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
        (lo.min(v), hi.max(v))
    });
    if max - min < 1e-8 {
        return Ok(None);
    }
    let step = (max - min) / (BINS - 1) as f64;
    let mut hist = vec![Complex64::default(); PAD];
    for v in samples() {
        let (i, t) = bin((v - min) / step);
        hist[START + i].re += 1. - t;
        hist[START + i + 1].re += t;
    }
    // Gaussian blur with FWHM 0.15 in log units. Use the Fourier
    // transform of the sampled kernel for both Wiener inversion and
    // the two convolutions in E[true log intensity | observed value].
    let sigma = 0.15 / (8. * 2_f64.ln()).sqrt() / step;
    let mut kernel: Vec<_> = (0..PAD)
        .map(|i| {
            let x = i.min(PAD - i) as f64 / sigma;
            Complex64::from((-0.5 * x * x).exp())
        })
        .collect();
    let mut planner = FftPlanner::new();
    let fft = planner.plan_fft_forward(PAD);
    let inverse = planner.plan_fft_inverse(PAD);
    fft.process(&mut hist);
    fft.process(&mut kernel);
    let scale = kernel[0].re;
    for (h, k) in hist.iter_mut().zip(&mut kernel) {
        *k /= scale;
        *h *= k.conj() / (k.norm_sqr() + 0.01);
    }
    inverse.process(&mut hist);
    let mut weighted = Vec::with_capacity(PAD);
    for (i, h) in hist.iter_mut().enumerate() {
        *h = Complex64::from(h.re.max(0.));
        weighted.push(*h * (i as f64 - START as f64));
    }
    // FFT normalization cancels in the ratio.
    for values in [&mut hist, &mut weighted] {
        fft.process(values);
        for (v, k) in values.iter_mut().zip(&kernel) {
            *v *= k;
        }
        inverse.process(values);
    }
    let mut residuals = [0.; BINS];
    for (i, value) in residuals.iter_mut().enumerate() {
        let j = i + START;
        if hist[j].re > 1e-12 {
            *value = step * (i as f64 - weighted[j].re / hist[j].re);
        }
        if !value.is_finite() {
            return Err(ProcessError::N4Fit);
        }
    }
    Ok(Some(Mapping {
        min,
        step,
        residuals,
    }))
}
