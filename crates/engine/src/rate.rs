pub fn check(input: u32, output: u32) -> Result<(), String> {
    if input == 48000 && output == 48000 {
        return Ok(());
    }
    Err(format!("Configure entrada e saída em 48 kHz (48000 Hz) no Windows. Entrada atual: {input} Hz. Saída atual: {output} Hz."))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn both_sides_must_match_48khz() {
        assert!(check(48000, 48000).is_ok());
        for (a, b) in [(44100, 48000), (48000, 96000), (44100, 44100)] {
            let msg = check(a, b).unwrap_err();
            assert!(msg.contains(&format!("Entrada atual: {a} Hz")));
            assert!(msg.contains(&format!("Saída atual: {b} Hz")));
        }
    }
}
