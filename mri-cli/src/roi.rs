use clap::Args;
use mri_nifti::{Result, visit_frames, write};
use mri_process::{VoxelBox, signal_stats, voxel_volume_mm3};
use serde_json::json;
use std::path::PathBuf;

#[derive(Args)]
#[command(
    after_help = "Both corners are included and can be supplied in either order. Volume requires a valid spatial transform and known units.\n\nExample\n  mri roi moving.nii.gz --from 45 30 14 --to 49 34 18 --mask-output box.nii.gz --json"
)]
pub(super) struct Roi {
    /// Source 3-D or 4-D .nii or .nii.gz file
    input: PathBuf,
    /// First corner in zero-based voxel indices
    #[arg(long, required=true, num_args=3, value_names=["I","J","K"])]
    from: Vec<usize>,
    /// Opposite corner in zero-based voxel indices
    #[arg(long, required=true, num_args=3, value_names=["I","J","K"])]
    to: Vec<usize>,
    /// Save a new 3-D binary mask on the source grid
    #[arg(long)]
    mask_output: Option<PathBuf>,
    /// Print one JSON object with the mean signal and temporal statistics
    #[arg(long)]
    json: bool,
}

impl Roi {
    pub(super) fn execute(self) -> Result<()> {
        let from = self.from.as_slice().try_into()?;
        let to = self.to.as_slice().try_into()?;
        let mut region = None;
        let mut signal = Vec::new();
        let header = visit_frames(self.input, |_, image| {
            let selected = match region {
                Some(selected) => selected,
                None => *region.insert(VoxelBox::new(image.shape(), from, to)?),
            };
            signal.push(selected.frame_mean(image)?);
            Ok(())
        })?;
        let region = region.ok_or("expected an image frame")?;
        let [from, to] = region.corners();
        let count = region.count();
        let volume = voxel_volume_mm3(&header.geometry)? * count as f64;
        let stats = signal_stats(&signal)?;
        if let Some(output) = self.mask_output {
            write(output, &region.mask(&header.geometry))?;
        }
        if self.json {
            return crate::info::print_json(json!({
                "from": from, "to": to, "count": count, "volume_mm3": volume,
                "signal": signal, "mean": stats.mean, "std_dev": stats.std_dev, "tsnr": stats.tsnr
            }));
        }
        println!(
            "from: {from:?}\nto: {to:?}\ncount: {count}\nvolume_mm3: {volume}\nsignal: {signal:?}"
        );
        println!("mean: {}\nstd_dev: {}", stats.mean, stats.std_dev);
        match stats.tsnr {
            Some(tsnr) => println!("tsnr: {tsnr}"),
            None => println!("tsnr: undefined"),
        }
        Ok(())
    }
}
