use std::borrow::Cow;

const CASED: &[[u8; 4]] = include_bytes!("../unicode/cased.bin").as_chunks().0;
const CASED_DARWIN: &[[u8; 4]] = include_bytes!("../unicode/cased-darwin.bin").as_chunks().0;

fn contains(bounds: &[[u8; 4]], c: char) -> bool {
    bounds.partition_point(|&edge| u32::from_le_bytes(edge) <= u32::from(c)) % 2 == 1
}

fn swift_cased_for<const INCLUDE_DARWIN_CASES: bool>(c: char) -> bool {
    c.is_ascii() || contains(CASED, c) || (INCLUDE_DARWIN_CASES && contains(CASED_DARWIN, c))
}

pub fn swift_cased(c: char) -> bool {
    swift_cased_for::<{ cfg!(target_vendor = "apple") }>(c)
}

pub fn has_no_case(c: char) -> bool {
    matches!(c, '\0'..='\u{7f}' | '\u{600}'..='\u{109f}' | '\u{2e80}'..='\u{a63f}' | '\u{1f000}'..)
}

fn change_case_for<const UPPER: bool, const INCLUDE_DARWIN_CASES: bool>(text: &str) -> Cow<'_, str> {
    let ascii = if UPPER { text.to_ascii_uppercase() } else { text.to_ascii_lowercase() };
    let bytes = text.as_bytes();
    let mut result = std::string::String::new();
    let (mut copied, mut at) = (0, 0);
    while let Some(&byte) = bytes.get(at) {
        if byte < 0x80 {
            let word = bytes[at..].first_chunk().map_or(!0, |word| u64::from_le_bytes(*word));
            at += ((word & 0x8080_8080_8080_8080).trailing_zeros() / 8).max(1) as usize;
            continue;
        }
        let start = at;
        let Some(c) = text[start..].chars().next() else {
            break;
        };
        at += c.len_utf8();
        let changed = match c {
            c if has_no_case(c) => continue,
            '\u{430}'..='\u{45f}' if !UPPER => continue,
            '\u{400}'..='\u{42f}' if UPPER => continue,
            '\u{410}'..='\u{42f}' => char::from_u32(c as u32 + 32),
            '\u{430}'..='\u{44f}' => char::from_u32(c as u32 - 32),
            _ => None,
        };
        let mut letters = [changed, None, None];
        if changed.is_none() {
            let (mut upper, mut lower) = (c.to_uppercase(), c.to_lowercase());
            letters = std::array::from_fn(|_| if UPPER { upper.next() } else { lower.next() });
            if letters == [Some(c), None, None] || !swift_cased_for::<INCLUDE_DARWIN_CASES>(c) {
                continue;
            }
        }
        if copied == 0 {
            result.reserve(text.len());
        }
        result.push_str(&ascii[copied..start]);
        result.extend(letters.into_iter().flatten());
        copied = at;
    }
    if copied > 0 {
        result.push_str(&ascii[copied..]);
        Cow::Owned(result)
    } else if ascii == text {
        Cow::Borrowed(text)
    } else {
        Cow::Owned(ascii)
    }
}

pub fn change_case<const UPPER: bool>(text: &str) -> Cow<'_, str> {
    change_case_for::<UPPER, { cfg!(target_vendor = "apple") }>(text)
}

pub fn compiler_case<const UPPER: bool>(text: &str) -> String {
    if text.is_ascii() {
        return if UPPER { text.to_ascii_uppercase() } else { text.to_ascii_lowercase() };
    }
    change_case_for::<UPPER, true>(text).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_modes_and_compiler_constants_remain_distinct_where_required() {
        assert_eq!(change_case_for::<true, false>("꟏"), "꟏");
        assert_eq!(change_case_for::<true, true>("꟏"), "꟎");
        assert_eq!(change_case_for::<false, false>("꟎"), "꟎");
        assert_eq!(change_case_for::<false, true>("꟎"), "꟏");
        assert_eq!(compiler_case::<true>("꟏ ɷ"), "꟎ ɷ");
        assert_eq!(compiler_case::<false>("꟎ ꟝"), "꟏ ꟝");
        assert_eq!(compiler_case::<true>("ɷ 𝽁"), "ɷ 𝽁");
        assert_eq!(compiler_case::<false>("꟝ 𝽀"), "꟝ 𝽀");
    }
}
