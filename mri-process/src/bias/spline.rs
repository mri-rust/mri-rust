//! Multilevel B-spline approximation. Accumulate along x first so fitting
//! and evaluating each row needs only four weights per voxel.
use super::{ProcessError, histogram::Mapping};

#[derive(Clone, Copy)]
struct Basis {
    start: usize,
    w: [f64; 4],
    norm2: f64,
}

impl Basis {
    fn new(position: f64, cells: usize) -> Self {
        let start = (position as usize).min(cells - 1);
        let t = position - start as f64;
        let u = 1. - t;
        let w = [
            u * u * u,
            4. - 6. * t * t + 3. * t * t * t,
            4. - 6. * u * u + 3. * u * u * u,
            t * t * t,
        ]
        .map(|v| v / 6.);
        Self {
            start,
            w,
            norm2: w.iter().map(|v| v * v).sum(),
        }
    }

    fn weights(self) -> impl Iterator<Item = (usize, f64)> {
        self.w
            .into_iter()
            .enumerate()
            .map(move |(i, v)| (self.start + i, v))
    }
}

pub(super) struct Lattice {
    axes: [Vec<Basis>; 3],
    side: usize,
}

impl Lattice {
    pub(super) fn new(grid: &itk::Geometry, cells: usize) -> Self {
        let axes = std::array::from_fn(|axis| {
            let n = grid.size()[axis];
            let mm = grid.spacing()[axis];
            let pitch = (n - 1) as f64 * mm / cells as f64;
            (0..n)
                .map(|i| Basis::new(i as f64 * mm / pitch, cells))
                .collect()
        });
        Self {
            axes,
            side: cells + 3,
        }
    }

    fn rows(&self) -> impl Iterator<Item = (Basis, Basis)> + '_ {
        self.axes[2]
            .iter()
            .flat_map(|&z| self.axes[1].iter().map(move |&y| (y, z)))
    }

    pub(super) fn update(
        &self,
        log: &mut [f64],
        mask: &[bool],
        map: &Mapping,
    ) -> Result<f64, ProcessError> {
        let xs = &self.axes[0];
        let n = self.side;
        let mut sums = vec![[0.; 2]; n.pow(3)];
        let mut line = vec![[0.; 2]; n];
        // Each sample proposes w * residual / sum(w²) at a control
        // point. Average these proposals weighted by w², where w is
        // the product of the three axis weights.
        for ((y, z), (values, keep)) in self
            .rows()
            .zip(log.chunks_exact(xs.len()).zip(mask.chunks_exact(xs.len())))
        {
            line.fill([0.; 2]);
            for ((x, &v), &use_sample) in xs.iter().zip(values).zip(keep) {
                if use_sample {
                    let residual = map.residual(v) / (x.norm2 * y.norm2 * z.norm2);
                    for (i, w) in x.weights() {
                        line[i][0] += w * w * w * residual;
                        line[i][1] += w * w;
                    }
                }
            }
            for (k, wz) in z.weights() {
                for (j, wy) in y.weights() {
                    let base = (k * n + j) * n;
                    let w = wz * wy;
                    for (sum, pair) in sums[base..base + n].iter_mut().zip(&line) {
                        sum[0] += w * w * w * pair[0];
                        sum[1] += w * w * pair[1];
                    }
                }
            }
        }
        let coeff: Vec<_> = sums
            .into_iter()
            .map(|[a, b]| if b > 0. { a / b } else { 0. })
            .collect();
        let mut row = vec![0.; n];
        let (mut count, mut mean, mut m2) = (0_f64, 0_f64, 0_f64);
        for ((y, z), (values, keep)) in self.rows().zip(
            log.chunks_exact_mut(xs.len())
                .zip(mask.chunks_exact(xs.len())),
        ) {
            row.fill(0.);
            for (k, wz) in z.weights() {
                for (j, wy) in y.weights() {
                    let base = (k * n + j) * n;
                    for (v, weight) in row.iter_mut().zip(&coeff[base..base + n]) {
                        *v += wz * wy * weight;
                    }
                }
            }
            for ((x, v), &use_sample) in xs.iter().zip(values).zip(keep) {
                let update = x.weights().map(|(i, w)| w * row[i]).sum::<f64>();
                *v -= update;
                if use_sample {
                    let ratio = (-update).exp();
                    count += 1.;
                    let delta = ratio - mean;
                    mean += delta / count;
                    m2 += delta * (ratio - mean);
                }
            }
        }
        let cv = (m2 / (count - 1.).max(1.)).sqrt() / mean;
        if cv.is_finite() {
            Ok(cv)
        } else {
            Err(ProcessError::N4Fit)
        }
    }
}
