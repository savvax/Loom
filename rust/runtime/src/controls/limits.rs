use super::{
    characters::{Characters, Clusters},
    field::{FieldError, position},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Keep,
    Wait,
    Cut { text: String, caret: usize },
}

#[derive(Clone, Copy, Default)]
pub struct Limit {
    pub count: usize,
    pub document_count: usize,
    pub secret: bool,
}

impl Limit {
    pub fn most(self) -> usize {
        let own = if self.secret { 0 } else { self.document_count };
        self.count.max(own)
    }
    pub fn exceeded(self, rules: &impl Characters, text: &str) -> Result<bool, FieldError> {
        Ok(self.count > 0 && Clusters::new(rules, text)?.nth(self.count).is_some())
    }
    pub fn check(
        self,
        rules: &impl Characters,
        text: &str,
        composing: bool,
        caret: impl FnOnce() -> usize,
    ) -> Result<Decision, FieldError> {
        if composing {
            return Ok(Decision::Wait);
        }
        let excess = Clusters::new(rules, text)?
            .count()
            .saturating_sub(self.most());
        if excess == 0 {
            return Ok(Decision::Keep);
        }
        let at = caret();
        let (byte, units) = position(text, at);
        if units != at {
            return Err(FieldError::InvalidRange);
        }
        let (head, tail) = text.split_at(byte);
        let count = Clusters::new(rules, head)?.count().saturating_sub(excess);
        let keep: usize = Clusters::new(rules, head)?
            .take(count)
            .map(|(_, g)| g.bytes)
            .sum();
        let mut result = String::with_capacity(keep + tail.len());
        result.push_str(&head[..keep]);
        let caret = result.encode_utf16().count();
        result.push_str(tail);
        Ok(Decision::Cut {
            text: result,
            caret,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::field::tests::FixtureCharacters;
    use super::*;
    fn limit(count: usize) -> Limit {
        Limit {
            count,
            ..Limit::default()
        }
    }
    fn typed(l: Limit, h: &str, t: &str) -> Decision {
        l.check(&FixtureCharacters, &format!("{h}{t}"), false, || {
            h.encode_utf16().count()
        })
        .unwrap()
    }
    fn cut(text: &str, caret: usize) -> Decision {
        Decision::Cut {
            text: text.into(),
            caret,
        }
    }
    #[test]
    fn only_more_than_limit() {
        for (l, t, v) in [
            (4, "", false),
            (4, "1234", false),
            (4, "12345", true),
            (0, &*"a".repeat(1000), false),
            (3, "👩‍👩‍👧👍🏽e\u{301}", false),
        ] {
            assert_eq!(limit(l).exceeded(&FixtureCharacters, t), Ok(v));
        }
    }
    #[test]
    fn last_typed_characters_go_tail_stays() {
        for (h, t, result, caret) in [
            ("123456", "", "1234", 4),
            ("19", "234", "1234", 1),
            ("1ab", "234", "1234", 1),
            ("1", "234567", "234567", 0),
        ] {
            assert_eq!(typed(limit(4), h, t), cut(result, caret));
        }
    }
    #[test]
    fn cut_whole_characters() {
        assert_eq!(typed(limit(2), "ab👩‍👩‍👧", ""), cut("ab", 2));
        assert_eq!(typed(limit(3), "👍🏽x", "yz"), cut("👍🏽yz", 4));
    }
    #[test]
    fn longer_document_stays_but_cannot_grow() {
        let long = Limit {
            document_count: 6,
            ..limit(3)
        };
        for s in ["abcdef", "abcde"] {
            assert_eq!(typed(long, s, ""), Decision::Keep)
        }
        assert_eq!(typed(long, "abcdefg", ""), cut("abcdef", 6));
        assert_eq!(
            typed(
                Limit {
                    document_count: 2,
                    ..long
                },
                "abcd",
                ""
            ),
            cut("abc", 3)
        );
        assert_eq!(
            typed(
                Limit {
                    secret: true,
                    ..long
                },
                "abcdef",
                ""
            ),
            cut("abc", 3)
        );
    }
    #[test]
    fn wait_for_composition_before_reading_caret() {
        let l = limit(4);
        assert_eq!(
            l.check(&FixtureCharacters, "12345", true, || panic!()),
            Ok(Decision::Wait)
        );
        assert_eq!(
            Limit {
                document_count: 5,
                ..l
            }
            .check(&FixtureCharacters, "12345", false, || panic!()),
            Ok(Decision::Keep)
        );
        assert_eq!(
            l.check(&FixtureCharacters, "12345", false, || 5),
            Ok(cut("1234", 4))
        );
    }
}
