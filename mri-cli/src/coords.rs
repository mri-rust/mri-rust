//! Report geometry without reading or sampling the image payload.
use crate::info::print_json;
use clap::Args;
use mri_nifti::{Result, read_header};
use mri_process::{SpatialForm, spatial_info, voxel_to_world, world_to_voxel};
use serde_json::json;
use std::path::PathBuf;

#[derive(Args)]
#[command(
    after_help = "Coordinates refer to voxel centres. Values may fall outside the image.\nExamples\n  mri coords scan.nii.gz --voxel 4 2 3\n  mri coords scan.nii.gz --world-mm -10 4.5 0 --json"
)]
pub(super) struct Coords {
    /// 3-D or 4-D .nii or .nii.gz file
    input: PathBuf,
    /// Map zero-based fractional voxel indices to millimetres
    #[arg(long, num_args=3, value_names=["I","J","K"], allow_negative_numbers=true, conflicts_with="world_mm")]
    voxel: Option<Vec<f64>>,
    /// Map world coordinates in millimetres to fractional voxel indices
    #[arg(long, num_args=3, value_names=["X","Y","Z"], allow_negative_numbers=true)]
    world_mm: Option<Vec<f64>>,
    /// Print one JSON object for scripts
    #[arg(long)]
    json: bool,
}

impl Coords {
    pub(super) fn execute(self) -> Result<()> {
        let h = read_header(self.input)?;
        let g = &h.geometry;
        let shape: [usize; 3] = h.shape[..3].try_into()?;
        let point = if let Some(v) = self.voxel {
            let ijk = v.as_slice().try_into()?;
            Some((ijk, voxel_to_world(g, ijk)?))
        } else if let Some(v) = self.world_mm {
            let mm = v.as_slice().try_into()?;
            Some((world_to_voxel(g, mm)?, mm))
        } else {
            None
        };
        let info = match spatial_info(g, shape) {
            Ok(info) => info,
            Err(e) => {
                if self.json {
                    return print_json(json!({"shape": shape, "sform_code": g.sform_code,
                        "qform_code": g.qform_code, "source": null, "orientation": null,
                        "reason": e.to_string()}));
                }
                println!("orientation: unknown\nreason: {e}");
                return Ok(());
            }
        };
        let source = match info.source {
            SpatialForm::Sform => "sform",
            SpatialForm::Qform => "qform",
        };
        let orientation = info.orientation();
        if self.json {
            let mut report = json!({
                "shape": shape, "sform_code": g.sform_code, "qform_code": g.qform_code,
                "source": source, "orientation": orientation,
                "origin_mm": info.origin_mm, "spacing_mm": info.spacing_mm,
                "directions": info.directions, "obliquity_deg": info.obliquity_deg,
                "max_corner_difference_mm": info.max_corner_difference_mm
            });
            if let Some((ijk, mm)) = point {
                report["voxel"] = json!(ijk);
                report["world_mm"] = json!(mm);
            }
            return print_json(report);
        }
        println!(
            "source: {source} (sform {}, qform {})",
            g.sform_code, g.qform_code
        );
        println!(
            "orientation: {}",
            orientation.as_deref().unwrap_or("ambiguous")
        );
        println!(
            "origin_mm: {:?}\nspacing_mm: {:?}",
            info.origin_mm, info.spacing_mm
        );
        println!("obliquity_deg: {:.6?}", info.obliquity_deg);
        if let Some(d) = info.max_corner_difference_mm {
            println!("max_corner_difference_mm: {d}");
        } else if g.sform_code > 0 && g.qform_code > 0 {
            println!("max_corner_difference_mm: unavailable (invalid qform)");
        }
        if let Some((ijk, mm)) = point {
            println!("voxel: {ijk:?}\nworld_mm: {mm:?}");
        }
        Ok(())
    }
}
