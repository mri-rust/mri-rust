use mri_process::{SignalStats, signal_stats};

/// Display indices for a voxel time course, with statistics from the full signal.
#[derive(Debug, PartialEq)]
pub struct SignalTrace {
    pub stats: SignalStats,
    /// Original frame indices in increasing order, including both endpoints.
    pub indices: Vec<usize>,
}

impl SignalTrace {
    /// Retain the minimum and maximum in each contiguous block of interior
    /// frames. At most `2 * columns + 2` samples are needed to draw the trace.
    /// Use the original signal for cursor values, including frames between peaks.
    pub fn new(samples: &[f32], columns: usize) -> super::Result<Self> {
        if columns == 0 {
            return Err("signal plot needs at least one column".into());
        }
        let stats = signal_stats(samples)?;
        let interior = samples.len().saturating_sub(2);
        if interior <= columns.saturating_mul(2) {
            return Ok(Self {
                stats,
                indices: (0..samples.len()).collect(),
            });
        }

        let width = interior.div_ceil(columns);
        let mut indices = Vec::with_capacity(2 * columns + 2);
        indices.push(0);
        for (group, block) in samples[1..samples.len() - 1].chunks(width).enumerate() {
            let start = 1 + group * width;
            let (mut low, mut high) = (0, 0);
            for (i, &value) in block.iter().enumerate().skip(1) {
                if value < block[low] {
                    low = i;
                }
                if value > block[high] {
                    high = i;
                }
            }
            // Flat blocks need both edges to avoid a slope across a plateau.
            if low == high {
                high = block.len() - 1;
            }
            indices.push(start + low.min(high));
            if low != high {
                indices.push(start + low.max(high));
            }
        }
        indices.push(samples.len() - 1);
        Ok(Self { stats, indices })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_trace_keeps_narrow_extrema_in_time_order() {
        let mut values = vec![0.; 32767];
        values[123] = 51.;
        values[124] = -52.;
        values[31200] = -53.;
        values[31201] = 54.;
        let trace = SignalTrace::new(&values, 320).unwrap();
        assert_eq!(trace.stats, signal_stats(&values).unwrap());
        assert!(trace.indices.len() <= 642);
        assert!(trace.indices.windows(2).all(|pair| pair[0] < pair[1]));
        for frame in [0, 123, 124, 31200, 31201, 32766] {
            assert!(trace.indices.contains(&frame));
        }
    }

    #[test]
    fn short_flat_and_invalid_signals() {
        assert_eq!(SignalTrace::new(&[1.], 1).unwrap().indices, [0]);
        assert_eq!(
            SignalTrace::new(&[2., -1., 3.], usize::MAX)
                .unwrap()
                .indices,
            [0, 1, 2]
        );
        assert_eq!(SignalTrace::new(&[5.; 9], 1).unwrap().indices, [0, 1, 7, 8]);
        assert!(SignalTrace::new(&[1.], 0).is_err());
        assert!(SignalTrace::new(&[], 1).is_err());
        assert!(SignalTrace::new(&[f32::INFINITY], 1).is_err());
    }
}
