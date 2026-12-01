/// Parses a Wizardry 8 `.IFL` (Image File List) animated texture manifest into frame filenames.
/// Supports optional 3ds Max frame-hold counts (e.g. `Fire01.tga 2`), repeating the frame accordingly.
pub fn parse_ifl(data: &[u8]) -> Vec<String> {
    let text: String = data.iter().map(|&b| b as char).collect();
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(fname) = parts.next() else {
            continue;
        };
        let hold = parts
            .next()
            .and_then(|n| n.parse::<usize>().ok())
            .unwrap_or(1)
            .clamp(1, 16);
        for _ in 0..hold {
            out.push(fname.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ifl_with_hold_counts_and_comments() {
        let raw = b"; torch sequence\r\nFire01.tga 2\r\nFire02.tga\r\n\r\nFire03.tga 3\r\n";
        let frames = parse_ifl(raw);
        assert_eq!(
            frames,
            vec![
                "Fire01.tga",
                "Fire01.tga",
                "Fire02.tga",
                "Fire03.tga",
                "Fire03.tga",
                "Fire03.tga",
            ]
        );
    }
}
