/// Parses a Wizardry 8 `.IFL` (Image File List) animated texture manifest into frame filenames.
pub fn parse_ifl(data: &[u8]) -> Vec<String> {
    let text: String = data.iter().map(|&b| b as char).collect();
    text.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .map(|l| l.to_string())
        .collect()
}
