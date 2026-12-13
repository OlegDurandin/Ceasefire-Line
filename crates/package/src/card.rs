//! The package's card picture (designer 2026-12-13): an optional `card.webp`
//! at the root of the package, shown on its card in «Пользовательские». Only
//! WebP (as the game's own illustrations, `assets/briefing/*.webp`), within
//! the byte and pixel limits of `data/package.json` `card`. The check reads
//! the WebP header only (RIFF, then the first chunk: VP8, VP8L or VP8X);
//! the browser decodes the picture.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::PackageError;

/// The card picture's name at the root of the package.
pub const CARD: &str = "card.webp";

/// `data/package.json` `card`: the picture's limits.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CardLimits {
    pub max_bytes: u64,
    pub max_width: u32,
    pub max_height: u32,
}

fn le(bytes: &[u8], at: usize, n: usize) -> Option<u32> {
    let s = bytes.get(at..at + n)?;
    Some(s.iter().rev().fold(0u32, |v, b| (v << 8) | u32::from(*b)))
}

/// Width and height of a WebP picture from its header; None — not WebP.
pub fn webp_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(0..4)? != b"RIFF" || bytes.get(8..12)? != b"WEBP" {
        return None;
    }
    let data = 20;
    match bytes.get(12..16)? {
        // Lossy: frame tag (3 bytes), start code 9d 01 2a, 14-bit width and height.
        b"VP8 " => {
            if bytes.get(data + 3..data + 6)? != [0x9d, 0x01, 0x2a] {
                return None;
            }
            Some((
                le(bytes, data + 6, 2)? & 0x3fff,
                le(bytes, data + 8, 2)? & 0x3fff,
            ))
        }
        // Lossless: signature 0x2f, then width − 1 and height − 1 in 14 bits each.
        b"VP8L" => {
            if *bytes.get(data)? != 0x2f {
                return None;
            }
            let v = le(bytes, data + 1, 4)?;
            Some(((v & 0x3fff) + 1, ((v >> 14) & 0x3fff) + 1))
        }
        // Extended: flags (4 bytes), canvas width − 1 and height − 1 in 24 bits each.
        b"VP8X" => Some((le(bytes, data + 4, 3)? + 1, le(bytes, data + 7, 3)? + 1)),
        _ => None,
    }
}

/// Checks the package's `card.webp`, if it has one: WebP, within the limits.
pub fn check_card(
    files: &BTreeMap<String, Vec<u8>>,
    limits: &CardLimits,
) -> Result<(), PackageError> {
    let Some(bytes) = files.get(CARD) else {
        return Ok(());
    };
    let size = bytes.len() as u64;
    if size > limits.max_bytes {
        return Err(PackageError::Card(format!(
            "{size} bytes, more than the limit {}",
            limits.max_bytes
        )));
    }
    let (w, h) =
        webp_size(bytes).ok_or_else(|| PackageError::Card("not a WebP picture".to_owned()))?;
    if w == 0 || h == 0 || w > limits.max_width || h > limits.max_height {
        return Err(PackageError::Card(format!(
            "{w}×{h} px, the limit is {}×{} px",
            limits.max_width, limits.max_height
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn riff(chunk: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut v = b"RIFF\0\0\0\0WEBP".to_vec();
        v.extend_from_slice(chunk);
        v.extend_from_slice(&(data.len() as u32).to_le_bytes());
        v.extend_from_slice(data);
        v
    }

    #[test]
    fn webp_headers_give_the_size() {
        // VP8: 640×360.
        let lossy = riff(
            b"VP8 ",
            &[0, 0, 0, 0x9d, 0x01, 0x2a, 0x80, 0x02, 0x68, 0x01],
        );
        assert_eq!(webp_size(&lossy), Some((640, 360)));
        // VP8L: 100×50 → 99 | 49 << 14.
        let v: u32 = 99 | (49 << 14);
        let mut d = vec![0x2f];
        d.extend_from_slice(&v.to_le_bytes());
        assert_eq!(webp_size(&riff(b"VP8L", &d)), Some((100, 50)));
        // VP8X: 1600×900.
        let mut d = vec![0u8; 4];
        d.extend_from_slice(&1599u32.to_le_bytes()[..3]);
        d.extend_from_slice(&899u32.to_le_bytes()[..3]);
        assert_eq!(webp_size(&riff(b"VP8X", &d)), Some((1600, 900)));
        assert_eq!(webp_size(b"\x89PNG\r\n\x1a\n0000000000000000"), None);
        assert_eq!(webp_size(b"RIFF"), None);
    }
}
