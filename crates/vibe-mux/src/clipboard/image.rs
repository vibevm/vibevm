#![deny(unsafe_code)]
pub const MAX_BYTES: usize = 3932160;
pub const EDGE: u32 = 2000;
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct ImageSize {
    width: u32,
    height: u32,
}
impl ImageSize {
    pub fn admit(width: u32, height: u32, bytes: usize, b64: usize) -> Option<Self> {
        (width > 0
            && height > 0
            && u64::from(width) * u64::from(height) <= 33554432
            && bytes <= 18874368
            && b64 <= 25165824)
            .then_some(Self { width, height })
    }
    pub fn dimensions(self) -> (u32, u32) {
        (self.width, self.height)
    }
    fn scale(self, f: f64) -> Self {
        let dim = |n: u32| (f64::from(n) * f).floor().max(1.) as u32;
        Self {
            width: dim(self.width),
            height: dim(self.height),
        }
    }
    fn constrain(self, max: u32) -> Self {
        self.scale((f64::from(max) / f64::from(self.width.max(self.height))).min(1.))
    }
    pub fn thumbnail(self) -> Self {
        self.constrain(320)
    }
    pub fn fit(self, mut encode: impl FnMut(Self) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
        let mut size = self.constrain(EDGE);
        for _ in 0..6 {
            let out = encode(size)?;
            if out.len() <= MAX_BYTES {
                return (!out.is_empty()).then_some(out);
            }
            let smaller = size.scale(0.9 * (MAX_BYTES as f64 / out.len() as f64).sqrt().min(1.));
            if smaller == size {
                break;
            }
            size = smaller;
        }
        None
    }
}
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & (crc & 1).wrapping_neg())
        }
    }
    !crc
}
fn word(b: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(..4)?.try_into().ok()?))
}
/// Validate the PNG container, not the compressed pixel stream.
pub fn validate_png(bytes: &[u8]) -> Option<ImageSize> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let mut input = bytes.strip_prefix(b"\x89PNG\r\n\x1a\n")?;
    let mut size = None;
    let mut indexed = false;
    let mut palette = false;
    let mut started = false;
    let mut finished = false;
    let mut payload = 0;
    while !input.is_empty() {
        let len = word(input)? as usize;
        let chunk = input.get(4..len.checked_add(8)?)?;
        let (name, data) = chunk.split_at(4);
        input = &input[8 + len..];
        if word(input)? != crc32(chunk)
            || !name.iter().all(u8::is_ascii_alphabetic)
            || name[2].is_ascii_lowercase()
        {
            return None;
        }
        input = &input[4..];
        match name {
            b"IHDR" if size.is_none() && len == 13 => {
                let w = word(data)?;
                let h = word(&data[4..])?;
                if w > EDGE
                    || h > EDGE
                    || data[10..] != [0, 0, 0]
                    || !matches!(
                        (data[9], data[8]),
                        (0, 1 | 2 | 4 | 8 | 16) | (2 | 4 | 6, 8 | 16) | (3, 1 | 2 | 4 | 8)
                    )
                {
                    return None;
                }
                indexed = data[9] == 3;
                size = Some(ImageSize::admit(w, h, bytes.len(), 0)?);
            }
            _ if size.is_none() => return None,
            b"PLTE" if !started && !palette && len > 0 && len <= 768 && len % 3 == 0 => {
                palette = true
            }
            b"IDAT" if !finished && (!indexed || palette) => {
                started = true;
                payload += len;
            }
            b"IEND" if input.is_empty() && len == 0 && payload > 0 => return size,
            _ if name[0].is_ascii_lowercase() => finished |= started,
            _ => return None,
        }
    }
    None
}
#[test]
fn limits() {
    assert!(ImageSize::admit(8192, 4097, 0, 0).is_none());
    let size = ImageSize::admit(4000, 2000, 1, 4).unwrap();
    assert_eq!(size.thumbnail().dimensions(), (320, 160));
    let mut seen = vec![];
    assert!(
        size.fit(|s| {
            seen.push(s.dimensions());
            Some(vec![0; MAX_BYTES + 1])
        })
        .is_none()
    );
    assert_eq!(seen.len(), 6);
    assert_eq!(seen[0], (2000, 1000));
    assert!(seen[1].0 <= 1800);
}
#[test]
fn png() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    assert_eq!(crc32(b"123456789"), 0xcbf43926);
    let mut b=STANDARD.decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=").unwrap();
    assert!(validate_png(&b).is_some());
    for n in 0..b.len() {
        assert!(validate_png(&b[..n]).is_none());
    }
    b[41] ^= 1;
    assert!(validate_png(&b).is_none());
}
