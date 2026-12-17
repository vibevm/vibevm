#![deny(unsafe_code)]

use std::borrow::Cow;

use chardetng::EncodingDetector;
use encoding_rs::{Encoding, UTF_8, UTF_16BE, UTF_16LE};

pub(crate) const PLAIN_THRESHOLD_BYTES: usize = 10 * 1024 * 1024;
pub(crate) const HARD_LIMIT_BYTES: usize = 100 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Eol {
    Lf,
    CrLf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EncodingInfo {
    pub(crate) encoding: &'static Encoding,
    pub(crate) has_bom: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpenClass {
    Full,
    PlainOnly,
    TooLarge { bytes: usize },
    Binary,
}

pub(crate) fn classify_open(total_bytes: usize, head: &[u8]) -> OpenClass {
    if total_bytes > HARD_LIMIT_BYTES {
        return OpenClass::TooLarge { bytes: total_bytes };
    }
    let utf16 = head.starts_with(b"\xff\xfe") || head.starts_with(b"\xfe\xff");
    if !utf16 && head[..head.len().min(8192)].contains(&0) {
        OpenClass::Binary
    } else if total_bytes > PLAIN_THRESHOLD_BYTES {
        OpenClass::PlainOnly
    } else {
        OpenClass::Full
    }
}

pub(crate) fn decode_bytes(raw: &[u8]) -> (String, EncodingInfo, Eol) {
    let (encoding, skip) = Encoding::for_bom(raw).unwrap_or_else(|| {
        if std::str::from_utf8(raw).is_ok() {
            return (UTF_8, 0);
        }
        let mut detector = EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
        let sample = &raw[..raw.len().min(64 * 1024)];
        detector.feed(sample, sample.len() == raw.len());
        (detector.guess(None, chardetng::Utf8Detection::Allow), 0)
    });
    let info = EncodingInfo {
        encoding,
        has_bom: skip != 0,
    };
    let (text, _) = encoding.decode_without_bom_handling(&raw[skip..]);
    let eol = if text.contains("\r\n") {
        Eol::CrLf
    } else {
        Eol::Lf
    };
    let normalized = if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.into_owned()
    };
    (normalized, info, eol)
}

pub(crate) fn encode_text(text: &str, info: EncodingInfo, eol: Eol) -> Vec<u8> {
    let text = match eol {
        Eol::Lf => Cow::Borrowed(text),
        Eol::CrLf => Cow::Owned(text.replace('\n', "\r\n")),
    };
    // encoding_rs maps UTF-16 output to UTF-8. Emit code units explicitly
    // to retain the original byte order, including for surrogate pairs.
    if info.encoding == UTF_16LE || info.encoding == UTF_16BE {
        let bytes = if info.encoding == UTF_16LE {
            u16::to_le_bytes
        } else {
            u16::to_be_bytes
        };
        return info
            .has_bom
            .then_some(0xfeff)
            .into_iter()
            .chain(text.encode_utf16())
            .flat_map(bytes)
            .collect();
    }
    let (encoded, _, _) = info.encoding.encode(&text);
    if info.has_bom && info.encoding == UTF_8 {
        [b"\xef\xbb\xbf".as_slice(), &encoded].concat()
    } else {
        encoded.into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_preserves_byte_order_and_surrogate_pairs() {
        for raw in [
            b"\xff\xfeA\x00\x3d\xd8\x00\xde",
            b"\xfe\xff\x00A\xd8\x3d\xde\x00",
        ] {
            assert_eq!(classify_open(raw.len(), raw), OpenClass::Full);
            let (text, info, eol) = decode_bytes(raw);
            assert_eq!(text, "A😀");
            assert_eq!(encode_text(&text, info, eol), raw);
        }
    }

    #[test]
    fn size_and_binary_boundaries() {
        let mut head = vec![b'a'; 8193];
        head[8192] = 0;
        assert_eq!(classify_open(PLAIN_THRESHOLD_BYTES, &head), OpenClass::Full);
        assert_eq!(classify_open(HARD_LIMIT_BYTES, &head), OpenClass::PlainOnly);
        head[8191] = 0;
        assert_eq!(classify_open(HARD_LIMIT_BYTES, &head), OpenClass::Binary);
        assert_eq!(
            classify_open(usize::MAX, &head),
            OpenClass::TooLarge { bytes: usize::MAX }
        );
    }
}
