//! MRI volume tools with optional NIfTI, processing, rendering, synthetic data and CLI features.
//!
//! For a smaller library build, disable defaults and enable just the features you use.
//! ```
//! # #[cfg(all(feature = "fake", feature = "process"))] {
//! let mut volume = mri::fake::phantom([32, 32, 16], 7)?;
//! mri::process::normalize(&mut volume)?;
//! assert_eq!(mri::process::stats(&volume)?.max, 1.0);
//! # }
//! # Ok::<(), mri::Error>(())
//! ```
#[cfg(feature = "cli")]
pub use mri_cli as cli;
pub use mri_core::*;
#[cfg(feature = "fake")]
pub use mri_fake as fake;
#[cfg(feature = "flair")]
pub use mri_flair as flair;
#[cfg(feature = "nifti")]
pub use mri_nifti as nifti;
#[cfg(feature = "process")]
pub use mri_process as process;
#[cfg(feature = "render")]
pub use mri_render as render;
