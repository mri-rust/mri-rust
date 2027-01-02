use mri_core::Volume;
use mri_process::{ProcessError, TemporalMap, TemporalStatistic::*, VoxelBox};

#[test]
fn rejected_frames_do_not_change_the_temporal_result() {
    let first = Volume::new([2, 1, 1], vec![1_000_000., -4.]).unwrap();
    let mut shifted = first.clone();
    shifted.geometry.affine[2][3] = 2.;
    let nonfinite = Volume::new([2, 1, 1], vec![42., f32::NAN]).unwrap();
    let wrong = Volume::new([1, 2, 1], vec![1., 2.]).unwrap();
    let last = Volume::new([2, 1, 1], vec![1_000_001., 2.]).unwrap();
    assert!(TemporalMap::new(Mean, &nonfinite).is_err());
    for (stat, expected) in [
        (Mean, [1_000_000.5, -1.]),
        (StdDev, [0.5, 3.]),
        (Min, [1_000_000., -4.]),
        (Max, [1_000_001., 2.]),
    ] {
        let mut map = TemporalMap::new(stat, &first).unwrap();
        assert_eq!(map.push(&shifted), Err(ProcessError::GridMismatch));
        assert_eq!(map.push(&wrong), Err(ProcessError::GridMismatch));
        assert_eq!(map.push(&nonfinite), Err(ProcessError::NonFinite));
        map.push(&last).unwrap();
        assert_eq!(map.finish().voxels(), expected);
    }
    assert_eq!(
        TemporalMap::new(StdDev, &first).unwrap().finish().voxels(),
        [0., 0.]
    );
    let region = VoxelBox::new([2, 1, 1], [0; 3], [0; 3]).unwrap();
    assert_eq!(region.frame_mean(&wrong), Err(ProcessError::GridMismatch));
    assert_eq!(region.frame_mean(&nonfinite), Err(ProcessError::NonFinite));
    assert_eq!(region.frame_mean(&last).unwrap(), 1_000_001.);
}
