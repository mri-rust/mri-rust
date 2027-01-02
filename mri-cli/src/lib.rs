//! Command-line tools for MRI volumes.
mod advanced;
mod batch;
mod coords;
mod flair;
mod info;
mod roi;
mod snapshot;
use clap::{Parser, Subcommand};
use mri_nifti::{Result, read, write};
use mri_process::{Fit, Normalization};
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(
    name = "mri",
    bin_name = "mri",
    version,
    about = "Read, write and process 3-D and 4-D NIfTI images",
    after_help = "Try a synthetic image\n  mri fake --seed 42 -o sample.nii.gz\n  mri info sample.nii.gz\n  mri preview sample.nii.gz\n  mri snapshot sample.nii.gz preview.png --grid 4 3\n\nUse .nii or .nii.gz inputs. Output files must be new."
)]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Generate a synthetic MRI phantom without patient data
    #[command(after_help = "Example: mri fake --seed 42 --shape 64,64,32 --output sample.nii.gz")]
    Fake {
        /// New .nii or .nii.gz file
        #[arg(short, long, default_value = "phantom.nii.gz")]
        output: PathBuf,
        /// Dimensions in voxels, in x,y,z order
        #[arg(long,value_name="X,Y,Z",default_value="128,128,64",value_parser=parse_shape)]
        shape: Shape,
        /// Repeatable noise seed
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// Generate a uniform ellipsoid with smooth multiplicative bias
        #[arg(long,conflicts_with_all=["frames","seed"])]
        biased: bool,
        /// Place one intensity-200 marker at (width/2, height/4, depth/2) on an anisotropic grid
        #[arg(long, conflicts_with_all=["biased","frames"])]
        landmark: bool,
        /// Generate a 4-D series with varying noise unless --moving is set
        #[arg(long)]
        frames: Option<usize>,
        /// Move a bright sphere through a fixed phantom at 250 ms per frame
        #[arg(long, requires = "frames")]
        moving: bool,
        /// Create a noiseless synthetic FLAIR image with fluid cavities
        #[arg(long, conflicts_with_all=["seed","biased","frames","landmark","map"])]
        flair: bool,
        /// Create a quantitative phantom map matching --flair
        #[arg(long, value_enum, conflicts_with_all=["seed","biased","frames","landmark"])]
        map: Option<flair::Map>,
        #[command(flatten)]
        timing: flair::Timing,
    },
    /// Simulate fluid-attenuated inversion recovery (FLAIR) for research
    #[command(
        subcommand,
        after_help = "Finite-TR model with optional partial inversion. Use quantitative maps in milliseconds, not T1- or T2-weighted scans. No clinical validation.\n\nExamples\n  mri fake --flair -o phantom.nii.gz\n  mri flair signal --t1-ms 4000 --t2-ms 2000\n  mri flair sweep --t1-ms 4000 --t2-ms 2000 --inversion-factor 0.8\n  mri flair synthesize out.nii.gz --t1 t1.nii --t2 t2.nii --pd pd.nii --report"
    )]
    Flair(flair::Flair),
    /// Inspect a 3-D volume or a 3-D/4-D header
    #[command(
        after_help = "Examples\n  mri info sample.nii.gz\n  mri info series.nii.gz --header-only --json"
    )]
    Info {
        /// Input .nii or .nii.gz file
        input: PathBuf,
        /// Skip voxels and statistics. Does not verify the image payload
        #[arg(long)]
        header_only: bool,
        /// Print one JSON object for scripts
        #[arg(long)]
        json: bool,
    },
    /// Check multiple 3-D or 4-D images and emit one JSON line per input
    Batch(batch::Batch),
    /// Inspect orientation or convert voxel and world coordinates using only the header
    Coords(coords::Coords),
    /// Measure an inclusive voxel box in a 3-D image or across all 4-D frames
    Roi(roi::Roi),
    /// Export one MRI slice or a montage as a PNG image
    Snapshot(snapshot::Command),
    /// Print a slice or montage as plain ASCII on standard output
    Preview(snapshot::Preview),
    /// Rewrite a volume as float32, optionally changing compression
    Convert { input: PathBuf, output: PathBuf },
    /// Measure voxel count, range, mean and population standard deviation
    Stats {
        input: PathBuf,
        /// Restrict the region to ones in a matching binary mask
        #[arg(long)]
        mask: Option<PathBuf>,
        /// Print one JSON object for scripts
        #[arg(long)]
        json: bool,
    },
    /// Scale to [0, 1] by default, optionally using a region or robust limits
    Normalize {
        input: PathBuf,
        output: PathBuf,
        /// Fit inside this binary mask and zero all other voxels
        #[arg(long)]
        mask: Option<PathBuf>,
        /// Clip to interpolated percentile bounds before scaling to [0, 1]
        #[arg(long, num_args=2, value_names=["LOW","HIGH"], conflicts_with="zscore")]
        percentiles: Option<Vec<f64>>,
        /// Standardize to population mean zero and standard deviation one
        #[arg(long)]
        zscore: bool,
        /// Print the fitted input range or z-score parameters
        #[arg(long)]
        report: bool,
    },
    /// Compare two matching binary masks with Dice and Jaccard scores
    Overlap {
        first: PathBuf,
        second: PathBuf,
        /// Print one JSON object for scripts
        #[arg(long)]
        json: bool,
    },
    /// Gaussian smoothing for continuous intensities (avoid label images)
    Smooth {
        input: PathBuf,
        output: PathBuf,
        /// Full width at half maximum in millimetres
        #[arg(long)]
        fwhm_mm: f64,
    },
    /// Write a binary mask where intensity is at least the cutoff
    Threshold {
        input: PathBuf,
        output: PathBuf,
        #[arg(long, allow_negative_numbers = true)]
        cutoff: f32,
    },
    #[command(flatten)]
    Advanced(advanced::Advanced),
}

#[derive(Clone)]
struct Shape([usize; 3]);

fn parse_shape(s: &str) -> std::result::Result<Shape, String> {
    let mut fields = s.split(',');
    let mut shape = [0; 3];
    for axis in &mut shape {
        *axis = fields
            .next()
            .and_then(|part| part.parse().ok())
            .ok_or("expected X,Y,Z")?;
    }
    if fields.next().is_some() {
        return Err("expected X,Y,Z".into());
    }
    mri_core::voxel_count(shape).map_err(|e| e.to_string())?;
    Ok(Shape(shape))
}

fn execute(command: Command) -> Result<()> {
    match command {
        Command::Advanced(command) => command.execute(),
        Command::Batch(command) => command.execute(),
        Command::Flair(command) => command.execute(),
        Command::Coords(command) => command.execute(),
        Command::Roi(command) => command.execute(),
        Command::Snapshot(command) => command.execute(),
        Command::Preview(command) => command.execute(),
        Command::Fake {
            output,
            shape,
            seed,
            biased,
            landmark,
            frames,
            moving,
            flair,
            map,
            timing,
        } => {
            if !flair && timing != flair::Timing::default() {
                return Err("model timings for fake require --flair".into());
            }
            if flair || map.is_some() {
                let contrast = match map {
                    Some(map) => map.into(),
                    None => mri_fake::Contrast::Flair(timing.sequence()?),
                };
                write(output, &mri_fake::relaxation_phantom(shape.0, contrast)?)
            } else if biased {
                write(output, &mri_fake::biased_phantom(shape.0)?.0)
            } else if landmark {
                write(output, &mri_fake::landmark_phantom(shape.0, seed)?)
            } else if let Some(n) = frames {
                let series = if moving {
                    mri_fake::moving(shape.0, n, seed)?
                } else {
                    mri_fake::repeated(shape.0, n, seed)?
                };
                mri_nifti::write_series(output, &series)
            } else {
                write(output, &mri_fake::phantom(shape.0, seed)?)
            }
        }
        Command::Info {
            input,
            header_only,
            json,
        } => info::inspect(&input, header_only, json),
        Command::Convert { input, output } => write(output, &read(input)?),
        Command::Stats { input, mask, json } => {
            let image = read(input)?;
            let mask = mask.map(read).transpose()?;
            let s = mri_process::region_stats(&image, mask.as_ref())?;
            if json {
                return info::print_json(serde_json::json!({
                    "count":s.count,"min":s.min,"max":s.max,"mean":s.mean,"std_dev":s.std_dev
                }));
            }
            println!(
                "count: {}\nmin: {}\nmax: {}\nmean: {}\nstd_dev: {}",
                s.count, s.min, s.max, s.mean, s.std_dev
            );
            Ok(())
        }
        Command::Normalize {
            input,
            output,
            mask,
            percentiles,
            zscore,
            report,
        } => {
            let mut image = read(input)?;
            let mask = mask.map(read).transpose()?;
            let method = match percentiles.as_deref() {
                Some(&[low, high]) => Normalization::Percentiles { low, high },
                Some(_) => return Err("expected two percentiles".into()),
                None if zscore => Normalization::ZScore,
                None => Normalization::MinMax,
            };
            let fit = mri_process::normalize_with(&mut image, mask.as_ref(), method)?;
            write(output, &image)?;
            if report {
                match fit {
                    Fit::Range { low, high } => println!("low: {low}\nhigh: {high}"),
                    Fit::ZScore { mean, std_dev } => println!("mean: {mean}\nstd_dev: {std_dev}"),
                }
            }
            Ok(())
        }
        Command::Overlap {
            first,
            second,
            json,
        } => {
            let o = mri_process::overlap(&read(first)?, &read(second)?)?;
            if json {
                return info::print_json(serde_json::json!({
                    "first":o.first,"second":o.second,"intersection":o.intersection,
                    "union":o.union,"dice":o.dice,"jaccard":o.jaccard
                }));
            }
            println!(
                "first: {}\nsecond: {}\nintersection: {}\nunion: {}\ndice: {}\njaccard: {}",
                o.first, o.second, o.intersection, o.union, o.dice, o.jaccard
            );
            Ok(())
        }
        Command::Smooth {
            input,
            output,
            fwhm_mm,
        } => {
            let mut image = read(input)?;
            mri_process::smooth(&mut image, fwhm_mm)?;
            write(output, &image)
        }
        Command::Threshold {
            input,
            output,
            cutoff,
        } => {
            let mut v = read(input)?;
            mri_process::threshold(&mut v, cutoff)?;
            write(output, &v)
        }
    }
}

/// Run the command with process arguments. Runtime failures return status 1.
pub fn run() -> ExitCode {
    // Ask clap for normal long help before it fills in generation defaults.
    let mut args: Vec<_> = std::env::args_os().collect();
    if args.len() == 1 || (args.len() == 2 && (args[1] == "fake" || args[1] == "flair")) {
        args.push("--help".into());
    }
    match execute(Args::parse_from(args).command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mri: {e}");
            ExitCode::FAILURE
        }
    }
}
