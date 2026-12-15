/// Playback endpoint for the virtual cable. CABLE Output is its recording side.
pub fn find_virtual_cable(outputs: &[String]) -> Option<usize> {
    outputs.iter().position(|name| {
        let lower = name.trim().to_ascii_lowercase();
        let base = lower.split_once(" (").map_or(lower.as_str(), |(s, _)| s);
        base == "cable input" || base == "vb-audio cable input"
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_playback_endpoint() {
        let names = [
            "CABLE Output (VB-Audio Virtual Cable)",
            "USB",
            "cAbLe INPUT (VB-Audio Virtual Cable)",
        ]
        .map(String::from);
        assert_eq!(find_virtual_cable(&names), Some(2));
        assert_eq!(find_virtual_cable(&names[..2]), None);
        assert_eq!(find_virtual_cable(&["Cable Input Monitor".into()]), None);
        assert_eq!(find_virtual_cable(&[]), None);
    }
}
