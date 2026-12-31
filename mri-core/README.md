# mri-core

Three-dimensional MRI volumes and spatial metadata.

`Volume::new([width, height, depth], values)` checks the shape and buffer
length. The x coordinate varies fastest. Read a voxel with `get([x,y,z])`
or use `voxels_mut()` for in-place updates. The geometry holds spacing,
spatial units and both NIfTI spatial transforms.
