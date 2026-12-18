//! 极简 PNG 解码器：只支持 8 位、非隔行的 RGB / RGBA（够用即可）。
//!
//! 用途：把 GitHub 同款 shields.io 徽章（assets/bilibili-badge.png）直接嵌进窗口，
//! 不引入 image 之类的额外依赖 —— 已有 flate2 就能 inflate。

use std::io::Read;

pub struct DecodedImage {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i32 + b as i32 - c as i32;
    let pa = (p - a as i32).abs();
    let pb = (p - b as i32).abs();
    let pc = (p - c as i32).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// 解码 PNG（8 位，color type 2=RGB / 6=RGBA，非隔行）。
pub fn decode_png(bytes: &[u8]) -> Result<DecodedImage, String> {
    if bytes.len() < 8 || &bytes[0..8] != [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A] {
        return Err("not a png file".into());
    }
    let mut pos = 8usize;
    let mut w = 0u32;
    let mut h = 0u32;
    let mut channels = 0usize;
    let mut idat: Vec<u8> = Vec::new();
    while pos + 8 <= bytes.len() {
        let len = u32::from_be_bytes([
            bytes[pos],
            bytes[pos + 1],
            bytes[pos + 2],
            bytes[pos + 3],
        ]) as usize;
        let ctype = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start + len;
        if data_end + 4 > bytes.len() {
            return Err("truncated png".into());
        }
        match ctype {
            b"IHDR" => {
                if len < 13 {
                    return Err("bad IHDR".into());
                }
                w = u32::from_be_bytes([bytes[data_start], bytes[data_start + 1], bytes[data_start + 2], bytes[data_start + 3]]);
                h = u32::from_be_bytes([bytes[data_start + 4], bytes[data_start + 5], bytes[data_start + 6], bytes[data_start + 7]]);
                let bit_depth = bytes[data_start + 8];
                let color_type = bytes[data_start + 9];
                let interlace = bytes[data_start + 12];
                if bit_depth != 8 {
                    return Err(format!("unsupported bit depth {}", bit_depth));
                }
                if interlace != 0 {
                    return Err("interlaced png unsupported".into());
                }
                channels = match color_type {
                    2 => 3,
                    6 => 4,
                    other => return Err(format!("unsupported color type {}", other)),
                };
            }
            b"IDAT" => idat.extend_from_slice(&bytes[data_start..data_end]),
            b"IEND" => break,
            _ => {}
        }
        pos = data_end + 4;
    }
    if w == 0 || h == 0 || idat.is_empty() {
        return Err("no image data".into());
    }

    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(&idat[..])
        .read_to_end(&mut raw)
        .map_err(|e| format!("inflate failed: {}", e))?;

    let stride = (w as usize) * channels;
    if raw.len() < (stride + 1) * h as usize {
        return Err("short pixel data".into());
    }
    let mut prev = vec![0u8; stride];
    let mut cur = vec![0u8; stride];
    let mut out = vec![0u8; w as usize * h as usize * 4];
    for y in 0..h as usize {
        let base = y * (stride + 1);
        let filter = raw[base];
        cur.copy_from_slice(&raw[base + 1..base + 1 + stride]);
        for i in 0..stride {
            let a = if i >= channels { cur[i - channels] } else { 0 };
            let b = prev[i];
            let c = if i >= channels { prev[i - channels] } else { 0 };
            cur[i] = match filter {
                0 => cur[i],
                1 => cur[i].wrapping_add(a),
                2 => cur[i].wrapping_add(b),
                3 => cur[i].wrapping_add((((a as u16) + (b as u16)) / 2) as u8),
                4 => cur[i].wrapping_add(paeth(a, b, c)),
                _ => return Err(format!("bad filter {}", filter)),
            };
        }
        for x in 0..w as usize {
            let si = x * channels;
            let di = (y * w as usize + x) * 4;
            out[di] = cur[si];
            out[di + 1] = cur[si + 1];
            out[di + 2] = cur[si + 2];
            out[di + 3] = if channels == 4 { cur[si + 3] } else { 255 };
        }
        prev.copy_from_slice(&cur);
    }
    Ok(DecodedImage { w, h, rgba: out })
}