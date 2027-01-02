//! Voxelwise summaries of aligned frames, in source index order.
use crate::ProcessError;
use mri_core::{Geometry, Volume};

/// One statistic over time at each spatial voxel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemporalStatistic {
    Mean,
    /// Population standard deviation, zero for one frame.
    StdDev,
    Min,
    Max,
}

enum State {
    Extremes(Volume),
    Moments {
        mean: Vec<f64>,
        m2: Option<Vec<f64>>,
    },
}

/// A streaming temporal reduction. All frames must share the same grid.
/// No movement correction or timing weights are applied.
pub struct TemporalMap {
    statistic: TemporalStatistic,
    shape: [usize; 3],
    geometry: Geometry,
    frames: usize,
    state: State,
}

fn check(frame: &Volume) -> Result<(), ProcessError> {
    if frame.voxels().iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(ProcessError::NonFinite)
    }
}

impl TemporalMap {
    /// Start with the first frame. Retained memory is independent of frame count.
    pub fn new(statistic: TemporalStatistic, first: &Volume) -> Result<Self, ProcessError> {
        check(first)?;
        let state = match statistic {
            TemporalStatistic::Min | TemporalStatistic::Max => State::Extremes(first.clone()),
            TemporalStatistic::Mean | TemporalStatistic::StdDev => State::Moments {
                mean: first.voxels().iter().copied().map(f64::from).collect(),
                m2: (statistic == TemporalStatistic::StdDev)
                    .then(|| vec![0.; first.voxels().len()]),
            },
        };
        Ok(Self {
            statistic,
            shape: first.shape(),
            geometry: first.geometry.clone(),
            frames: 1,
            state,
        })
    }

    /// Reject an invalid frame without changing the accumulator.
    pub fn push(&mut self, frame: &Volume) -> Result<(), ProcessError> {
        if frame.shape() != self.shape || frame.geometry != self.geometry {
            return Err(ProcessError::GridMismatch);
        }
        check(frame)?;
        self.frames += 1;
        match &mut self.state {
            State::Extremes(result) => {
                let combine = if self.statistic == TemporalStatistic::Min {
                    f32::min
                } else {
                    f32::max
                };
                for (value, &next) in result.voxels_mut().iter_mut().zip(frame.voxels()) {
                    *value = combine(*value, next);
                }
            }
            State::Moments { mean, m2 } => {
                // Welford's updates keep small variations visible on a large baseline.
                for (i, (avg, &next)) in mean.iter_mut().zip(frame.voxels()).enumerate() {
                    let value = f64::from(next);
                    let delta = value - *avg;
                    *avg += delta / self.frames as f64;
                    if let Some(squares) = m2 {
                        squares[i] += delta * (value - *avg);
                    }
                }
            }
        }
        Ok(())
    }

    /// Consume the accumulator and return a 3-D float32 volume on the input grid.
    pub fn finish(self) -> Volume {
        let values = match self.state {
            State::Extremes(result) => return result,
            State::Moments { mean, m2: None } => mean.into_iter().map(|v| v as f32).collect(),
            State::Moments {
                mean,
                m2: Some(squares),
            } => {
                drop(mean);
                squares
                    .into_iter()
                    .map(|v| (v / self.frames as f64).sqrt() as f32)
                    .collect()
            }
        };
        let mut output = Volume::new(self.shape, values).expect("one result per input voxel");
        output.geometry = self.geometry;
        output
    }
}
