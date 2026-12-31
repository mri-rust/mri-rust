//! Command-line tools for MRI volumes.
use clap::{Parser, Subcommand};
use mri_nifti::{Result, read, write};
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(
    name = "mri",
    bin_name = "mri",
    version,
    about = "Read, write and process 3-D NIfTI images",
    after_help = "Use .nii or .nii.gz paths. Output files must be new."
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
    },
    /// Show dimensions, voxel spacing and intensity statistics
    Info { input: PathBuf },
    /// Rewrite a volume as float32, optionally changing compression
    Convert { input: PathBuf, output: PathBuf },
    /// Scale intensities to [0, 1] (constant images become zero)
    Normalize { input: PathBuf, output: PathBuf },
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
        Command::Fake {
            output,
            shape,
            seed,
        } => write(output, &mri_fake::phantom(shape.0, seed)?),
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
        Command::Normalize { input, output } => {
            let mut v = read(input)?;
            mri_process::normalize(&mut v)?;
            write(output, &v)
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
    match execute(Args::parse().command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mri: {e}");
            ExitCode::FAILURE
        }
    }
}
