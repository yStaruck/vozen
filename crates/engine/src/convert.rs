//! Conversion at the device boundary. Buffers are supplied by the caller.
pub trait Sample: Copy {
    fn to_float(self) -> f32;
    fn from_float(x: f32) -> Self;
}

impl Sample for f32 {
    fn to_float(self) -> f32 {
        if self.is_finite() {
            self
        } else {
            0.0
        }
    }
    fn from_float(x: f32) -> Self {
        x.to_float().clamp(-1.0, 1.0)
    }
}
impl Sample for i16 {
    fn to_float(self) -> f32 {
        self as f32 / 32768.0
    }
    fn from_float(x: f32) -> Self {
        (x.to_float() * 32768.0).round() as i16
    }
}
impl Sample for u16 {
    fn to_float(self) -> f32 {
        (self as f32 - 32768.0) / 32768.0
    }
    fn from_float(x: f32) -> Self {
        (i16::from_float(x) as i32 + 32768) as u16
    }
}

pub fn mono<T: Sample>(frame: &[T]) -> f32 {
    frame.iter().map(|x| x.to_float()).sum::<f32>() / frame.len().max(1) as f32
}

/// Return false before touching the destination if the frame count is invalid.
pub fn downmix<T: Sample>(input: &[T], channels: usize, out: &mut [f32]) -> bool {
    if channels == 0 || channels.checked_mul(out.len()) != Some(input.len()) {
        return false;
    }
    for (frame, dest) in input.chunks_exact(channels).zip(out) {
        *dest = mono(frame);
    }
    true
}

pub fn upmix<T: Sample>(input: &[f32], channels: usize, out: &mut [T]) -> bool {
    if channels == 0 || channels.checked_mul(input.len()) != Some(out.len()) {
        return false;
    }
    for (src, frame) in input.iter().zip(out.chunks_exact_mut(channels)) {
        frame.fill(T::from_float(*src));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integer_round_trip() {
        for x in 0..=u16::MAX {
            assert_eq!(u16::from_float(x.to_float()), x);
            assert_eq!(i16::from_float((x as i16).to_float()), x as i16);
        }
        assert_eq!(u16::from_float(f32::NAN), 32768);
        assert_eq!(i16::from_float(2.0), i16::MAX);
    }
    #[test]
    fn stereo_frames() {
        let mut out = [0.0; 2];
        assert!(downmix(&[-1.0, 1.0, 0.25, 0.75], 2, &mut out));
        assert_eq!(out, [0.0, 0.5]);
        let mut result = [0i16; 4];
        assert!(upmix(&out, 2, &mut result));
        assert_eq!(result, [0, 0, 16384, 16384]);
        assert!(!downmix(&[0u16; 3], 2, &mut out));
        assert!(!upmix(&out, 0, &mut result));
    }
}
