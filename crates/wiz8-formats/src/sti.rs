use thiserror::Error;

pub const STCI_MAGIC: &[u8; 4] = b"STCI";
pub const STCI_HEADER_SIZE: usize = 64;
pub const STCI_FLAG_RGB: u32 = 0x0004;
pub const STCI_FLAG_INDEXED: u32 = 0x0008;
pub const STCI_FLAG_ETRLE_COMPRESSED: u32 = 0x0020;

#[derive(Debug, Error)]
pub enum StiError {
    #[error("STI buffer too short ({0} bytes)")]
    TooShort(usize),
    #[error("Invalid STI magic (expected 'STCI')")]
    InvalidMagic,
    #[error("Unsupported STI format (flags=0x{flags:x}, bpp={bpp})")]
    UnsupportedFormat { flags: u32, bpp: u8 },
    #[error("Malformed STI data: {0}")]
    Malformed(String),
}

#[derive(Debug, Clone)]
pub struct RgbaFrame {
    pub width: u32,
    pub height: u32,
    pub x_offset: i16,
    pub y_offset: i16,
    /// Tightly packed RGBA8888 pixels (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct StiImage {
    pub width: u16,
    pub height: u16,
    pub flags: u32,
    pub bpp: u8,
    pub frames: Vec<RgbaFrame>,
}

fn read_u16(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes(b[off..off + 2].try_into().unwrap())
}

fn read_i16(b: &[u8], off: usize) -> i16 {
    i16::from_le_bytes(b[off..off + 2].try_into().unwrap())
}

fn read_u32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(b[off..off + 4].try_into().unwrap())
}

fn extract_channel(pixel: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max_val = mask >> shift;
    let val = (pixel & mask) >> shift;
    ((val * 255 + max_val / 2) / max_val) as u8
}

impl StiImage {
    pub fn parse(data: &[u8]) -> Result<Self, StiError> {
        if data.len() < STCI_HEADER_SIZE {
            return Err(StiError::TooShort(data.len()));
        }
        if &data[0..4] != STCI_MAGIC {
            return Err(StiError::InvalidMagic);
        }

        let _original_size = read_u32(data, 4);
        let stored_size = read_u32(data, 8) as usize;
        let transparent_value = read_u32(data, 12);
        let flags = read_u32(data, 16);
        let height = read_u16(data, 20);
        let width = read_u16(data, 22);
        let bpp = data[44];

        if (flags & STCI_FLAG_RGB) != 0 && bpp == 16 {
            let r_mask = read_u32(data, 24);
            let g_mask = read_u32(data, 28);
            let b_mask = read_u32(data, 32);
            let a_mask = read_u32(data, 36);
            let pixel_count = (width as usize) * (height as usize);
            let expected_bytes = pixel_count * 2;
            if data.len() < STCI_HEADER_SIZE + expected_bytes {
                return Err(StiError::Malformed(format!(
                    "16-bit RGB STI truncated: need {} bytes, have {}",
                    STCI_HEADER_SIZE + expected_bytes,
                    data.len()
                )));
            }
            let src = &data[STCI_HEADER_SIZE..STCI_HEADER_SIZE + expected_bytes];
            let mut rgba = Vec::with_capacity(pixel_count * 4);
            for i in 0..pixel_count {
                let px = u16::from_le_bytes([src[i * 2], src[i * 2 + 1]]) as u32;
                let r = extract_channel(px, r_mask);
                let g = extract_channel(px, g_mask);
                let b = extract_channel(px, b_mask);
                let a = if a_mask != 0 {
                    extract_channel(px, a_mask)
                } else {
                    255
                };
                rgba.extend_from_slice(&[r, g, b, a]);
            }
            return Ok(Self {
                width,
                height,
                flags,
                bpp,
                frames: vec![RgbaFrame {
                    width: width as u32,
                    height: height as u32,
                    x_offset: 0,
                    y_offset: 0,
                    rgba,
                }],
            });
        }

        if (flags & STCI_FLAG_INDEXED) != 0 && bpp == 8 {
            let palette_colors = read_u32(data, 24) as usize;
            let num_sub_images = read_u16(data, 28) as usize;
            let pal_start = STCI_HEADER_SIZE;
            let pal_bytes = palette_colors * 3;
            if data.len() < pal_start + pal_bytes {
                return Err(StiError::Malformed("palette truncated".into()));
            }
            let palette = &data[pal_start..pal_start + pal_bytes];
            let trans_idx = (transparent_value & 0xff) as u8;

            if (flags & STCI_FLAG_ETRLE_COMPRESSED) != 0 {
                let sub_table_start = pal_start + pal_bytes;
                let sub_table_bytes = num_sub_images * 16;
                let pixel_base = sub_table_start + sub_table_bytes;
                if data.len() < pixel_base {
                    return Err(StiError::Malformed("sub-image table truncated".into()));
                }
                let mut frames = Vec::with_capacity(num_sub_images);
                for idx in 0..num_sub_images {
                    let s = sub_table_start + idx * 16;
                    let data_off = read_u32(data, s) as usize;
                    let data_len = read_u32(data, s + 4) as usize;
                    let x_offset = read_i16(data, s + 8);
                    let y_offset = read_i16(data, s + 10);
                    let sub_h = read_u16(data, s + 12) as usize;
                    let sub_w = read_u16(data, s + 14) as usize;
                    let stream_start = pixel_base + data_off;
                    let stream_end = stream_start.saturating_add(data_len).min(data.len());
                    let stream = &data[stream_start..stream_end];

                    let rgba = decode_etrle(stream, sub_w, sub_h, palette, trans_idx);
                    frames.push(RgbaFrame {
                        width: sub_w as u32,
                        height: sub_h as u32,
                        x_offset,
                        y_offset,
                        rgba,
                    });
                }
                return Ok(Self {
                    width,
                    height,
                    flags,
                    bpp,
                    frames,
                });
            } else {
                // Uncompressed 8-bit indexed image
                let pixel_start = pal_start + pal_bytes;
                let pixel_count = (width as usize) * (height as usize);
                if data.len() < pixel_start + pixel_count.min(stored_size) {
                    return Err(StiError::Malformed("indexed pixels truncated".into()));
                }
                let mut rgba = vec![0u8; pixel_count * 4];
                for (i, &ci) in data[pixel_start..pixel_start + pixel_count]
                    .iter()
                    .enumerate()
                {
                    if ci == trans_idx {
                        rgba[i * 4 + 3] = 0;
                    } else {
                        let po = (ci as usize) * 3;
                        if po + 2 < palette.len() {
                            rgba[i * 4] = palette[po];
                            rgba[i * 4 + 1] = palette[po + 1];
                            rgba[i * 4 + 2] = palette[po + 2];
                            rgba[i * 4 + 3] = 255;
                        }
                    }
                }
                return Ok(Self {
                    width,
                    height,
                    flags,
                    bpp,
                    frames: vec![RgbaFrame {
                        width: width as u32,
                        height: height as u32,
                        x_offset: 0,
                        y_offset: 0,
                        rgba,
                    }],
                });
            }
        }

        Err(StiError::UnsupportedFormat { flags, bpp })
    }
}

/// Decodes Sir-Tech ETRLE compressed 8-bit sprite data into RGBA8888.
/// Control byte:
/// - `0x00` => end of scanline
/// - bit 7 set (`b & 0x80 != 0`) => transparent run of length `b & 0x7F`
/// - bit 7 clear (`b > 0`) => literal run of `b` palette indices
fn decode_etrle(
    stream: &[u8],
    width: usize,
    height: usize,
    palette: &[u8],
    trans_idx: u8,
) -> Vec<u8> {
    let mut rgba = vec![0u8; width * height * 4];
    let mut x = 0usize;
    let mut y = 0usize;
    let mut pos = 0usize;

    while pos < stream.len() && y < height {
        let ctrl = stream[pos];
        pos += 1;
        if ctrl == 0 {
            x = 0;
            y += 1;
            continue;
        }
        if (ctrl & 0x80) != 0 {
            let skip = (ctrl & 0x7f) as usize;
            x = x.saturating_add(skip);
        } else {
            let count = ctrl as usize;
            for _ in 0..count {
                if pos >= stream.len() {
                    break;
                }
                let ci = stream[pos];
                pos += 1;
                if x < width {
                    let dst = (y * width + x) * 4;
                    if ci != trans_idx {
                        let po = (ci as usize) * 3;
                        if po + 2 < palette.len() {
                            rgba[dst] = palette[po];
                            rgba[dst + 1] = palette[po + 1];
                            rgba[dst + 2] = palette[po + 2];
                            rgba[dst + 3] = 255;
                        }
                    }
                }
                x += 1;
            }
        }
    }
    rgba
}
