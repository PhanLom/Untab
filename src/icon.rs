//! Icon files. The interface decodes whatever a site offers and hands over
//! plain pixels, so no image library is needed here.

use crate::config::invalid;
use serde::Deserialize;
use std::io;

/// What the interface sends: one PNG for large sizes, raw pixels for small.
#[derive(Deserialize)]
pub struct IconData {
    /// 256 x 256, base64.
    png: String,
    bitmaps: Vec<Bitmap>,
}

#[derive(Deserialize)]
struct Bitmap {
    size: u32,
    /// Rows from top to bottom, 4 bytes per pixel, base64.
    rgba: String,
}

pub struct Icon {
    pub png: Vec<u8>,
    images: Vec<(u32, Vec<u8>)>,
}

impl IconData {
    pub fn decode(&self) -> io::Result<Icon> {
        let png = from_base64(&self.png).ok_or_else(|| invalid("invalid icon"))?;
        let is_256 = png.get(16..24) == Some(&[0, 0, 1, 0, 0, 0, 1, 0][..]);
        if !png.starts_with(b"\x89PNG\r\n\x1a\n") || !is_256 {
            return Err(invalid("invalid icon"));
        }
        let mut images = Vec::new();
        for bitmap in &self.bitmaps {
            let rgba = from_base64(&bitmap.rgba).ok_or_else(|| invalid("invalid icon"))?;
            if !(1..=128).contains(&bitmap.size) || rgba.len() as u32 != bitmap.size.pow(2) * 4 {
                return Err(invalid("invalid icon"));
            }
            images.push((bitmap.size, device_independent_bitmap(bitmap.size, &rgba)));
        }
        images.push((256, png.clone()));
        Ok(Icon { png, images })
    }
}

fn device_independent_bitmap(size: u32, rgba: &[u8]) -> Vec<u8> {
    let mut dib = Vec::new();
    dib.extend(40u32.to_le_bytes());
    dib.extend(size.to_le_bytes());
    dib.extend((size * 2).to_le_bytes()); // colours and mask
    dib.extend(1u16.to_le_bytes());
    dib.extend(32u16.to_le_bytes());
    dib.extend([0; 24]);
    for row in rgba.chunks_exact(size as usize * 4).rev() {
        for pixel in row.chunks_exact(4) {
            dib.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    // The mask is unused with an alpha channel but must be present.
    dib.resize(dib.len() + (size.div_ceil(32) * 4 * size) as usize, 0);
    dib
}

/// A directory entry without its last field, the position of the image.
fn directory_entry(size: u32, image: &[u8]) -> Vec<u8> {
    let side = if size >= 256 { 0 } else { size as u8 };
    let mut entry = vec![side, side, 0, 0, 1, 0, 32, 0];
    entry.extend((image.len() as u32).to_le_bytes());
    entry
}

fn directory_header(count: usize) -> Vec<u8> {
    let mut header = vec![0, 0, 1, 0];
    header.extend((count as u16).to_le_bytes());
    header
}

impl Icon {
    pub fn ico(&self) -> Vec<u8> {
        let mut file = directory_header(self.images.len());
        let mut offset = 6 + 16 * self.images.len();
        for (size, image) in &self.images {
            file.extend(directory_entry(*size, image));
            file.extend((offset as u32).to_le_bytes());
            offset += image.len();
        }
        file.extend(self.images.iter().flat_map(|(_, image)| image));
        file
    }
}

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn to_base64(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().fold(0u32, |bits, b| bits << 8 | u32::from(*b)) << (8 * (3 - chunk.len()));
        for position in 0..4 {
            if position <= chunk.len() {
                text.push(ALPHABET[(bits >> (18 - 6 * position) & 63) as usize] as char);
            } else {
                text.push('=');
            }
        }
    }
    text
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=').as_bytes();
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    for chunk in text.chunks(4) {
        let mut bits = 0u32;
        for byte in chunk {
            let value = match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            bits = bits << 6 | u32::from(value);
        }
        bits <<= 6 * (4 - chunk.len());
        bytes.extend(&bits.to_be_bytes()[1..chunk.len()]);
    }
    Some(bytes)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A valid header is all the decoder looks at.
    pub fn sample() -> Icon {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x01\0\0\0\x01\0".to_vec();
        png.extend([8, 6, 0, 0, 0]);
        let data = IconData {
            png: to_base64(&png),
            bitmaps: [16, 48]
                .map(|size| Bitmap { size, rgba: to_base64(&vec![200; (size * size * 4) as usize]) })
                .into(),
        };
        data.decode().unwrap()
    }

    #[test]
    fn base64() {
        for text in ["", "a", "ab", "abc", "abcd"] {
            assert_eq!(from_base64(&to_base64(text.as_bytes())).unwrap(), text.as_bytes());
        }
        assert_eq!(to_base64(b"Untab"), "VW50YWI=");
        assert!(from_base64("a b").is_none());
    }

    #[test]
    fn ico_file() {
        let icon = sample();
        let file = icon.ico();
        assert_eq!(file[..6], [0, 0, 1, 0, 3, 0]);
        // Every directory entry points at its image; the last one is the PNG.
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(number(6 + 8), 40 + 16 * 16 * 4 + 16 * 4);
        assert_eq!(number(6 + 12), 6 + 16 * 3);
        assert_eq!(file[number(6 + 32 + 12)..], icon.png);
    }
}
