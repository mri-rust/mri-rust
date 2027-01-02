# mri-core

Three-dimensional MRI volumes and spatial metadata.

`Volume::new([width, height, depth], values)` checks the shape and buffer
length. The x coordinate varies fastest. Read a voxel with `get([x,y,z])`
or use `voxels_mut()` for in-place updates. The geometry holds spacing,
spatial units and both NIfTI spatial transforms.

`Series::new([width, height, depth, frames], values)` stores complete
x-fastest frames consecutively. `frame(i)` borrows one slice of the buffer,
`volume(i)` copies a 3D image and `signal([x,y,z])` returns a time course.
Timing units are recorded independently of spatial units.
`Timing::interval_seconds()` and `Timing::offset_seconds()` convert seconds,
milliseconds or microseconds to seconds. Unknown units, frequency units
and nonfinite values return `None`. Intervals must also be positive.
