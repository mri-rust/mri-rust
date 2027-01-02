//! Allowlisted reports. Keep input paths and free-text header fields out of stdout.
use mri_nifti::{Header, Result, read_header, read_with_header};
use serde_json::{Value, json};
use std::{io::Write, path::Path};

pub(super) fn print_json(value: Value) -> Result<()> {
    let mut out = std::io::stdout().lock();
    serde_json::to_writer(&mut out, &value)?;
    writeln!(out)?;
    Ok(())
}

pub(super) fn temporal_units(code: u8) -> &'static str {
    match code {
        8 => "s",
        16 => "ms",
        24 => "µs",
        32 => "Hz",
        40 => "ppm",
        48 => "rad/s",
        _ => "unknown",
    }
}

fn spatial_units(code: u8) -> &'static str {
    match code {
        1 => "m",
        2 => "mm",
        3 => "µm",
        _ => "unknown units",
    }
}

pub(super) fn header_json(header: &Header) -> Value {
    let g = &header.geometry;
    let mut report = json!({
        "shape": header.shape, "datatype": header.datatype,
        "spacing": g.spacing, "units": spatial_units(g.units),
        "qform_code": g.qform_code, "sform_code": g.sform_code
    });
    if let Some(t) = header.timing {
        report["timing"] =
            json!({"step": t.step, "offset": t.offset, "units": temporal_units(t.units)});
    }
    report
}

pub(super) fn inspect(path: &Path, header_only: bool, json: bool) -> Result<()> {
    let (header, stats) = if header_only {
        (read_header(path)?, None)
    } else {
        let (header, volume) = read_with_header(path)?;
        (header, Some(mri_process::stats(&volume)?))
    };
    if json {
        let mut report = header_json(&header);
        if let Some(s) = stats {
            report["stats"] = json!({"min":s.min,"max":s.max,"mean":s.mean});
        }
        return print_json(report);
    }
    let g = header.geometry;
    let units = spatial_units(g.units);
    let shape = header
        .shape
        .iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(" × ");
    let [dx, dy, dz] = g.spacing;
    println!("shape: {shape}\nspacing: {dx} × {dy} × {dz} {units}");
    if let Some(s) = stats {
        println!("min: {}\nmax: {}\nmean: {}", s.min, s.max, s.mean);
    } else {
        println!(
            "datatype: {}\nqform_code: {}\nsform_code: {}",
            header.datatype, g.qform_code, g.sform_code
        );
        if let Some(t) = header.timing {
            let units = temporal_units(t.units);
            println!("step: {} {units}\noffset: {} {units}", t.step, t.offset);
        }
    }
    Ok(())
}
