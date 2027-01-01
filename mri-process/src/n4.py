"""Private stdin/stdout adapter. x varies fastest, so the array axes are z,y,x."""
import sys

import numpy as np
import SimpleITK as sitk

shape = tuple(map(int, sys.argv[1:4]))
spacing = tuple(map(float, sys.argv[4:7]))
count = int(np.prod(shape))
source = np.frombuffer(sys.stdin.buffer.read(count * 4), dtype=np.float32)
selection = np.frombuffer(sys.stdin.buffer.read(count), dtype=np.uint8)
image = sitk.GetImageFromArray(source.reshape(shape[::-1]))
image.SetSpacing(spacing)
mask = sitk.GetImageFromArray(selection.reshape(shape[::-1]))
mask.CopyInformation(image)
n4 = sitk.N4BiasFieldCorrectionImageFilter()
n4.SetMaximumNumberOfIterations([30, 20, 10])
n4.Execute(image, mask)
log_field = n4.GetLogBiasFieldAsImage(image)
field = np.exp(sitk.GetArrayViewFromImage(log_field))
sys.stdout.buffer.write(field.astype(np.float32, copy=False).tobytes())
