//! The voice path always runs at 48 kHz. Devices at other rates are converted on both sides.
use vozen_core::resample::Resampler;

pub const RATE: u32 = 48000;

/// Converter between two rates, or `None` when they are already equal.
pub fn converter(from: u32, to: u32) -> Result<Option<Resampler>, String> {
    if from == to {
        return Ok(None);
    }
    Resampler::new(from, to).map(Some).ok_or_else(|| {
        let device = if from == RATE { to } else { from };
        format!("Taxa de {device} Hz não suportada. Escolha 44100 ou 48000 Hz nas propriedades do dispositivo no Windows.")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn common_rates_convert_and_odd_ones_explain() {
        assert!(converter(RATE, RATE).unwrap().is_none());
        for rate in [8000, 16000, 22050, 32000, 44100, 88200, 96000, 192000] {
            assert!(converter(rate, RATE).unwrap().is_some());
            assert!(converter(RATE, rate).unwrap().is_some());
        }
        for (a, b) in [(44101, RATE), (RATE, 44101)] {
            assert!(converter(a, b).err().unwrap().contains("44101 Hz"));
        }
    }
}
