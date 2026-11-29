//! Sir-Tech `.STI` bitmap font wrapper (`Data/Fonts/*.STI`).
//!
//! Visually verified against `FONTS/LARGEFONT.STI` (93 glyphs, 17px) and
//! `FONTS/WIZ_TEXT_FONT.STI` (154 glyphs, 11px): Sir-Tech stores printable
//! ASCII in JA2/Wizardry glyph order (`A-Z`, `a-z`, `0-9`, punctuation), NOT
//! sequential ASCII 33..125.

use crate::sti::{RgbaFrame, StiError, StiImage};

#[derive(Debug, Clone)]
pub struct BitmapFont {
    pub glyphs: Vec<RgbaFrame>,
    pub line_height: u32,
    pub space_advance: u32,
    pub letter_spacing: i32,
}

impl BitmapFont {
    pub fn parse(sti_bytes: &[u8]) -> Result<Self, StiError> {
        let img = StiImage::parse(sti_bytes)?;
        let line_height = img
            .frames
            .iter()
            .map(|f| f.height)
            .max()
            .unwrap_or(12)
            .max(8);
        // Derive natural space width from 'a' / 'I' glyph width if present
        let space_advance = img
            .frames
            .get(26) // 'a'
            .map(|f| (f.width * 2 / 3).max(4))
            .unwrap_or((line_height / 3).max(4));
        Ok(Self {
            glyphs: img.frames,
            line_height,
            space_advance,
            letter_spacing: 1,
        })
    }

    /// Maps an ASCII character to its Sir-Tech `.STI` glyph index (`0..=92`).
    pub fn char_to_glyph_index(ch: char) -> Option<usize> {
        match ch {
            'A'..='Z' => Some((ch as u8 - b'A') as usize),
            'a'..='z' => Some(26 + (ch as u8 - b'a') as usize),
            '0'..='9' => Some(52 + (ch as u8 - b'0') as usize),
            '!' => Some(62),
            '@' => Some(63),
            '#' => Some(64),
            '$' => Some(65),
            '%' => Some(66),
            '^' => Some(67),
            '&' => Some(68),
            '*' => Some(69),
            '(' => Some(70),
            ')' => Some(71),
            '-' => Some(72),
            '_' => Some(73),
            '+' => Some(74),
            '=' => Some(75),
            '|' => Some(76),
            '\\' => Some(77),
            '{' => Some(78),
            '}' => Some(79),
            '[' => Some(80),
            ']' => Some(81),
            ':' => Some(82),
            ';' => Some(83),
            '"' => Some(84),
            '\'' => Some(85),
            '<' => Some(86),
            '>' => Some(87),
            ',' => Some(88),
            '.' => Some(89),
            '?' => Some(90),
            '/' => Some(91),
            '`' | '~' => Some(92),
            _ => None,
        }
    }

    pub fn glyph(&self, ch: char) -> Option<&RgbaFrame> {
        let idx = Self::char_to_glyph_index(ch)?;
        self.glyphs.get(idx)
    }

    /// Measure single-line pixel width at `scale = 1.0`.
    pub fn measure_width(&self, text: &str) -> f32 {
        let mut x = 0i32;
        for ch in text.chars() {
            if ch == ' ' {
                x += self.space_advance as i32;
            } else if let Some(g) = self.glyph(ch) {
                x += g.width as i32 + self.letter_spacing;
            } else {
                x += self.space_advance as i32;
            }
        }
        x.max(0) as f32
    }
}
