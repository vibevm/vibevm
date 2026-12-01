//! Convert the supported Telegram formatting subset without changing UTF-16 coordinates.
use super::TelegramError;
use crate::spot::markdown::{TelegramEntity, TelegramEntityKind as K};
use grammers_tl_types::{enums::MessageEntity as M, types as t};
fn invalid() -> TelegramError {
    TelegramError::Internal("invalid Telegram caption entity".into())
}
pub(super) fn to_wire(text: &str, entities: &[TelegramEntity]) -> Result<Vec<M>, TelegramError> {
    crate::spot::markdown::validate_caption(text)?;
    let mut boundaries = vec![false; text.encode_utf16().count() + 1];
    boundaries[0] = true;
    let mut pos = 0;
    for c in text.chars() {
        pos += c.len_utf16();
        boundaries[pos] = true;
    }
    entities
        .iter()
        .map(|e| {
            if matches!(&e.kind,K::TextUrl{url} if !crate::spot::markdown::safe_url(url)) {
                return Err(invalid());
            }
            let end = e.offset.checked_add(e.length).ok_or_else(invalid)?;
            if e.length == 0
                || boundaries.get(e.offset as usize) != Some(&true)
                || boundaries.get(end as usize) != Some(&true)
            {
                return Err(invalid());
            };
            let offset = e.offset as i32;
            let length = e.length as i32;
            Ok(match &e.kind {
                K::Bold => M::Bold(t::MessageEntityBold { offset, length }),
                K::Italic => M::Italic(t::MessageEntityItalic { offset, length }),
                K::Underline => M::Underline(t::MessageEntityUnderline { offset, length }),
                K::Strikethrough => M::Strike(t::MessageEntityStrike { offset, length }),
                K::Spoiler => M::Spoiler(t::MessageEntitySpoiler { offset, length }),
                K::Code => M::Code(t::MessageEntityCode { offset, length }),
                K::Blockquote => M::Blockquote(t::MessageEntityBlockquote {
                    offset,
                    length,
                    collapsed: false,
                }),
                K::ExpandableBlockquote => M::Blockquote(t::MessageEntityBlockquote {
                    offset,
                    length,
                    collapsed: true,
                }),
                K::TextUrl { url } => M::TextUrl(t::MessageEntityTextUrl {
                    offset,
                    length,
                    url: url.clone(),
                }),
                K::Pre { language } => M::Pre(t::MessageEntityPre {
                    offset,
                    length,
                    language: language.clone().unwrap_or_default(),
                }),
            })
        })
        .collect()
}
pub(super) fn from_wire(entity: &M) -> Option<TelegramEntity> {
    let (offset, length, kind) = match entity {
        M::Bold(x) => (x.offset, x.length, K::Bold),
        M::Italic(x) => (x.offset, x.length, K::Italic),
        M::Underline(x) => (x.offset, x.length, K::Underline),
        M::Strike(x) => (x.offset, x.length, K::Strikethrough),
        M::Spoiler(x) => (x.offset, x.length, K::Spoiler),
        M::Code(x) => (x.offset, x.length, K::Code),
        M::Blockquote(x) => (
            x.offset,
            x.length,
            if x.collapsed {
                K::ExpandableBlockquote
            } else {
                K::Blockquote
            },
        ),
        M::TextUrl(x) => (x.offset, x.length, K::TextUrl { url: x.url.clone() }),
        M::Pre(x) => (
            x.offset,
            x.length,
            K::Pre {
                language: (!x.language.is_empty()).then(|| x.language.clone()),
            },
        ),
        _ => return None,
    };
    Some(TelegramEntity {
        offset: offset.try_into().ok()?,
        length: length.try_into().ok()?,
        kind,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spot::markdown::markdown_to_telegram;

    #[test]
    fn quote_kinds_round_trip_with_collapsed_flag() {
        let formatted = markdown_to_telegram(">! 🚀\n**> more\n> plain");
        let wire = to_wire(&formatted.text, &formatted.entities).unwrap();
        assert!(
            matches!(&wire[0], M::Blockquote(x) if x.collapsed && x.offset == 0 && x.length == 7)
        );
        assert!(matches!(&wire[1], M::Blockquote(x) if !x.collapsed));
        let restored: Vec<_> = wire.iter().filter_map(from_wire).collect();
        assert_eq!(restored, formatted.entities);
    }

    #[test]
    fn expandable_quotes_reject_invalid_utf16_boundaries() {
        for (offset, length) in [(1, 1), (0, 1), (0, 3), (0, 0), (u32::MAX, 1)] {
            let entity = TelegramEntity {
                offset,
                length,
                kind: K::ExpandableBlockquote,
            };
            assert!(to_wire("🚀", &[entity]).is_err());
        }
        assert!(
            from_wire(&M::Blockquote(t::MessageEntityBlockquote {
                offset: -1,
                length: 1,
                collapsed: true,
            }))
            .is_none()
        );
    }
}
