//! A sound's shape: how loud each slice of it is, for the bars in the
//! detail pane.

/// How many bars a sound gets.
pub(in crate::shell) const BARS: usize = 64;

/// The loudest sample of each of [`BARS`] slices, 0 to 1, with the loudest
/// slice at 1 so a quiet sound shows its shape too.
pub(in crate::shell) fn bars(samples: &[f32]) -> Vec<f32> {
    let slice = samples.len().div_ceil(BARS).max(1);
    let mut bars: Vec<f32> = samples
        .chunks(slice)
        .map(|slice| {
            let peak = |peak: f32, sample: &f32| peak.max(sample.abs());
            slice.iter().fold(0., peak)
        })
        .collect();
    bars.resize(BARS, 0.);
    let loudest = bars.iter().copied().fold(0., f32::max);
    if loudest > 0. {
        for bar in &mut bars {
            *bar /= loudest;
        }
    }
    bars
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_follow_the_loudness_whatever_the_volume() {
        let mut samples = vec![0.; BARS * 10];
        samples[0] = -0.1;
        samples[BARS * 10 - 1] = 0.05;
        let bars = bars(&samples);
        assert_eq!(bars.len(), BARS);
        assert_eq!((bars[0], bars[1], bars[BARS - 1]), (1., 0., 0.5));
    }

    #[test]
    fn silence_and_nothing_are_flat() {
        assert_eq!(bars(&[]), vec![0.; BARS]);
        assert_eq!(bars(&[0.; 7]), vec![0.; BARS]);
    }
}
