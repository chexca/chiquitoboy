use std::path::Path;

pub const CHB_MAGIC: [u8; 4] = *b"CHQB";
pub const CHB_VERSION: u16 = 1;

const HEADER_SIZE: usize = 52; // 0x34 bytes
const TITLE_LEN: usize = 32;
const PALETTE_ENTRIES: usize = 256;
const PALETTE_BYTES: usize = PALETTE_ENTRIES * 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sprite {
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u8>, // length == width as usize * height as usize, index 0 = transparent
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cartridge {
    pub title: String,
    pub entry_pc: u32,
    pub code: Vec<u32>,
    pub palette: [[u8; 4]; 256], // RGBA, index 0 = [0,0,0,0] transparent
    pub sprites: Vec<Sprite>,
}

impl Cartridge {
    /// Serializes the cartridge to the Little-Endian `.chb` binary format.
    pub fn to_bytes(&self) -> Vec<u8> {
        let sprite_bytes: usize = self
            .sprites
            .iter()
            .map(|s| 4 + s.width as usize * s.height as usize)
            .sum();
        let total_size = HEADER_SIZE + self.code.len() * 4 + PALETTE_BYTES + sprite_bytes;
        let mut out = Vec::with_capacity(total_size);

        // 0x00: magic (4B)
        out.extend_from_slice(&CHB_MAGIC);
        // 0x04: version (u16 LE)
        out.extend_from_slice(&CHB_VERSION.to_le_bytes());
        // 0x06: flags (u16 LE, reserved 0)
        out.extend_from_slice(&0u16.to_le_bytes());
        // 0x08: entry_pc (u32 LE)
        out.extend_from_slice(&self.entry_pc.to_le_bytes());
        // 0x0C: code_words (u32 LE)
        out.extend_from_slice(&(self.code.len() as u32).to_le_bytes());
        // 0x10: sprite_count (u32 LE)
        out.extend_from_slice(&(self.sprites.len() as u32).to_le_bytes());

        // 0x14: title (32B UTF-8, zero-padded; truncate cleanly at UTF-8 char boundary)
        let mut title_buf = [0u8; TITLE_LEN];
        let mut end = 0;
        for (idx, ch) in self.title.char_indices() {
            let next = idx + ch.len_utf8();
            if next <= TITLE_LEN {
                end = next;
            } else {
                break;
            }
        }
        title_buf[..end].copy_from_slice(&self.title.as_bytes()[..end]);
        out.extend_from_slice(&title_buf);

        // 0x34: code words (u32 LE)
        for &word in &self.code {
            out.extend_from_slice(&word.to_le_bytes());
        }

        // palette (256 * 4 bytes RGBA)
        for rgba in &self.palette {
            out.extend_from_slice(rgba);
        }

        // sprites: width (u16 LE), height (u16 LE), pixels ([u8; width * height])
        for sprite in &self.sprites {
            out.extend_from_slice(&sprite.width.to_le_bytes());
            out.extend_from_slice(&sprite.height.to_le_bytes());
            let expected = sprite.width as usize * sprite.height as usize;
            if sprite.pixels.len() >= expected {
                out.extend_from_slice(&sprite.pixels[..expected]);
            } else {
                out.extend_from_slice(&sprite.pixels);
                out.resize(out.len() + (expected - sprite.pixels.len()), 0);
            }
        }

        out
    }

    /// Deserializes a cartridge from Little-Endian `.chb` bytes.
    pub fn from_bytes(data: &[u8]) -> Result<Self, String> {
        if data.len() < HEADER_SIZE {
            return Err(format!(
                "Truncated .chb header: expected at least {HEADER_SIZE} bytes, got {}",
                data.len()
            ));
        }

        if data[0..4] != CHB_MAGIC {
            return Err(format!(
                "Invalid .chb magic: expected {:?}, got {:?}",
                CHB_MAGIC,
                &data[0..4]
            ));
        }

        let version = read_u16_le(data, 0x04)?;
        if version != CHB_VERSION {
            return Err(format!(
                "Unsupported .chb version: expected {CHB_VERSION}, got {version}"
            ));
        }

        let _flags = read_u16_le(data, 0x06)?;
        let entry_pc = read_u32_le(data, 0x08)?;
        let code_words = read_u32_le(data, 0x0C)? as usize;
        let sprite_count = read_u32_le(data, 0x10)? as usize;

        let title_slice = &data[0x14..0x34];
        let title_end = title_slice
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(TITLE_LEN);
        let title = std::str::from_utf8(&title_slice[..title_end])
            .map_err(|e| format!("Invalid UTF-8 in cartridge title: {e}"))?
            .to_string();

        let mut offset = HEADER_SIZE;

        let code_bytes = code_words
            .checked_mul(4)
            .ok_or_else(|| "Code size overflow".to_string())?;
        let code_end = offset
            .checked_add(code_bytes)
            .ok_or_else(|| "Code offset overflow".to_string())?;
        if data.len() < code_end {
            return Err(format!(
                "Truncated .chb code section: need {code_end} bytes, got {}",
                data.len()
            ));
        }

        let mut code = Vec::with_capacity(code_words);
        for i in 0..code_words {
            code.push(read_u32_le(data, offset + i * 4)?);
        }
        offset = code_end;

        let palette_end = offset
            .checked_add(PALETTE_BYTES)
            .ok_or_else(|| "Palette offset overflow".to_string())?;
        if data.len() < palette_end {
            return Err(format!(
                "Truncated .chb palette section: need {palette_end} bytes, got {}",
                data.len()
            ));
        }

        let mut palette = [[0u8; 4]; PALETTE_ENTRIES];
        for (i, entry) in palette.iter_mut().enumerate() {
            let p = offset + i * 4;
            entry.copy_from_slice(&data[p..p + 4]);
        }
        offset = palette_end;

        let mut sprites = Vec::with_capacity(sprite_count);
        for idx in 0..sprite_count {
            let sprite_hdr_end = offset
                .checked_add(4)
                .ok_or_else(|| "Sprite header offset overflow".to_string())?;
            if data.len() < sprite_hdr_end {
                return Err(format!(
                    "Truncated sprite #{idx} header at offset {offset}"
                ));
            }
            let width = read_u16_le(data, offset)?;
            let height = read_u16_le(data, offset + 2)?;
            offset = sprite_hdr_end;

            let pixel_len = (width as usize)
                .checked_mul(height as usize)
                .ok_or_else(|| format!("Sprite #{idx} dimensions overflow"))?;
            let pixels_end = offset
                .checked_add(pixel_len)
                .ok_or_else(|| format!("Sprite #{idx} pixel offset overflow"))?;
            if data.len() < pixels_end {
                return Err(format!(
                    "Truncated sprite #{idx} pixels: need {pixels_end} bytes, got {}",
                    data.len()
                ));
            }

            let pixels = data[offset..pixels_end].to_vec();
            offset = pixels_end;
            sprites.push(Sprite {
                width,
                height,
                pixels,
            });
        }

        Ok(Self {
            title,
            entry_pc,
            code,
            palette,
            sprites,
        })
    }

    /// Saves the serialized cartridge to `path`.
    pub fn save_to_file(&self, path: &Path) -> Result<(), String> {
        let bytes = self.to_bytes();
        std::fs::write(path, bytes)
            .map_err(|e| format!("Failed to write cartridge to {}: {e}", path.display()))
    }

    /// Loads and parses a cartridge from `path`.
    pub fn load_from_file(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path)
            .map_err(|e| format!("Failed to read cartridge from {}: {e}", path.display()))?;
        Self::from_bytes(&bytes)
    }
}

fn read_u16_le(data: &[u8], offset: usize) -> Result<u16, String> {
    let slice = data
        .get(offset..offset + 2)
        .ok_or_else(|| format!("Unexpected EOF reading u16 at offset {offset}"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(data: &[u8], offset: usize) -> Result<u32, String> {
    let slice = data
        .get(offset..offset + 4)
        .ok_or_else(|| format!("Unexpected EOF reading u32 at offset {offset}"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_cartridge() -> Cartridge {
        let mut palette = [[0u8; 4]; 256];
        palette[0] = [0, 0, 0, 0];
        palette[1] = [255, 255, 255, 255];
        palette[2] = [220, 40, 60, 255];
        palette[255] = [10, 20, 30, 200];

        Cartridge {
            title: "Chiquito Quest!".to_string(),
            entry_pc: 0x0000_0010,
            code: vec![0x2008_002A, 0x0C09_BEEF, 0xFC00_0000],
            palette,
            sprites: vec![
                Sprite {
                    width: 2,
                    height: 2,
                    pixels: vec![0, 1, 2, 255],
                },
                Sprite {
                    width: 3,
                    height: 1,
                    pixels: vec![1, 0, 2],
                },
            ],
        }
    }

    #[test]
    fn roundtrip_bytes_and_layout() {
        let cart = sample_cartridge();
        let bytes = cart.to_bytes();

        // Check exact header fields per HARDWARE.md §6
        assert_eq!(&bytes[0x00..0x04], b"CHQB");
        assert_eq!(u16::from_le_bytes([bytes[0x04], bytes[0x05]]), 1);
        assert_eq!(u16::from_le_bytes([bytes[0x06], bytes[0x07]]), 0);
        assert_eq!(
            u32::from_le_bytes([bytes[0x08], bytes[0x09], bytes[0x0A], bytes[0x0B]]),
            0x0000_0010
        );
        assert_eq!(
            u32::from_le_bytes([bytes[0x0C], bytes[0x0D], bytes[0x0E], bytes[0x0F]]),
            3
        );
        assert_eq!(
            u32::from_le_bytes([bytes[0x10], bytes[0x11], bytes[0x12], bytes[0x13]]),
            2
        );
        assert_eq!(&bytes[0x14..0x14 + 15], b"Chiquito Quest!");
        assert!(bytes[0x14 + 15..0x34].iter().all(|&b| b == 0));

        let decoded = Cartridge::from_bytes(&bytes).expect("roundtrip should succeed");
        assert_eq!(decoded, cart);
    }

    #[test]
    fn invalid_magic_returns_error() {
        let mut bytes = sample_cartridge().to_bytes();
        bytes[0..4].copy_from_slice(b"NOPE");
        let err = Cartridge::from_bytes(&bytes).unwrap_err();
        assert!(err.contains("magic"), "unexpected error: {err}");
    }

    #[test]
    fn invalid_version_returns_error() {
        let mut bytes = sample_cartridge().to_bytes();
        bytes[4..6].copy_from_slice(&2u16.to_le_bytes());
        let err = Cartridge::from_bytes(&bytes).unwrap_err();
        assert!(err.contains("version"), "unexpected error: {err}");
    }

    #[test]
    fn truncated_data_returns_error() {
        let bytes = sample_cartridge().to_bytes();
        assert!(Cartridge::from_bytes(&bytes[..10]).is_err());
        assert!(Cartridge::from_bytes(&bytes[..bytes.len() - 1]).is_err());
    }

    #[test]
    fn long_utf8_title_truncates_cleanly() {
        let mut cart = sample_cartridge();
        // 17 two-byte chars = 34 bytes > 32
        cart.title = "á".repeat(17);
        let bytes = cart.to_bytes();
        let decoded = Cartridge::from_bytes(&bytes).expect("truncated UTF-8 should be valid");
        assert_eq!(decoded.title, "á".repeat(16));
    }

    #[test]
    fn save_and_load_file_roundtrip() {
        let cart = sample_cartridge();
        let path = std::env::temp_dir().join("chiquitoboy_cartridge_test.chb");
        cart.save_to_file(&path).expect("save_to_file");
        let loaded = Cartridge::load_from_file(&path).expect("load_from_file");
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded, cart);
    }
}
