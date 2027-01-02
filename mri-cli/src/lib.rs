//! Command-line tools for MRI volumes.
mod advanced;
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
    after_help = "Use .nii or .nii.gz paths. Output files must be new."
)]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    #[command(flatten)]
    Advanced(advanced::Advanced),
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
        /// Generate a 4-D series with repeated structure and varying noise
        #[arg(long)]
        frames: Option<usize>,
    },
    /// Show dimensions, voxel spacing and intensity statistics
    Info { input: PathBuf },
    /// Rewrite a volume as float32, optionally changing compression
    Convert { input: PathBuf, output: PathBuf },
    /// Measure voxel count, range, mean and population standard deviation
    Stats {
        input: PathBuf,
        /// Restrict the region to ones in a matching binary mask
        #[arg(long)]
        mask: Option<PathBuf>,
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
    Overlap { first: PathBuf, second: PathBuf },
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
        Command::Fake {
            output,
            shape,
            seed,
            biased,
            frames,
        } => {
            if biased {
                write(output, &mri_fake::biased_phantom(shape.0)?.0)
            } else if let Some(n) = frames {
                mri_nifti::write_series(output, &mri_fake::repeated(shape.0, n, seed)?)
            } else {
                write(output, &mri_fake::phantom(shape.0, seed)?)
            }
        }
        Command::Info { input } => {
            let v = read(input)?;
            let stats = mri_process::stats(&v)?;
            let [x, y, z] = v.shape();
            let [dx, dy, dz] = v.geometry.spacing;
            let units = match v.geometry.units {
                1 => "m",
                2 => "mm",
                3 => "µm",
                _ => "unknown units",
            };
            println!(
                "shape: {x} × {y} × {z}\nspacing: {dx} × {dy} × {dz} {units}\nmin: {}\nmax: {}\nmean: {}",
                stats.min, stats.max, stats.mean
            );
            Ok(())
        }
        Command::Convert { input, output } => write(output, &read(input)?),
        Command::Stats { input, mask } => {
            let image = read(input)?;
            let mask = mask.map(read).transpose()?;
            let s = mri_process::region_stats(&image, mask.as_ref())?;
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
        Command::Overlap { first, second } => {
            let o = mri_process::overlap(&read(first)?, &read(second)?)?;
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
    if args.len() == 1 || (args.len() == 2 && args[1] == "fake") {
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
