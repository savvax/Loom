use super::role::Role;
use super::trim;

#[derive(Default)]
pub struct Content {
    pub parts: Vec<String>,
    pub help: String,
    pub state: Option<(Role, bool)>,
}

impl Content {
    pub fn named(&mut self, label: String) -> (String, Vec<String>) {
        if !label.is_empty() {
            return (label, Vec::new());
        }
        let mut parts = std::mem::take(&mut self.parts);
        if parts.is_empty() {
            return (String::new(), parts);
        }
        let details = parts.split_off(1);
        (parts.pop().unwrap_or_default(), details)
    }
}

pub fn is_chevron(c: char) -> bool {
    matches!(c, '>' | '›' | '→' | '❯')
}

pub fn trimmed(text: &str) -> String {
    let mut left = trim(text);
    while let Some(last) = left.chars().next_back()
        && is_chevron(last)
        && left.len() > last.len_utf8()
    {
        left = trim(&left[..left.len() - last.len_utf8()]);
    }
    left.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trailing_chevron_is_not_spoken() {
        for (text, want) in [
            (" Privacy › ", "Privacy"),
            ("Next > >", "Next"),
            (">", ">"),
            ("a > b", "a > b"),
            ("\u{200b} x \n", "x"),
        ] {
            assert_eq!(trimmed(text), want);
        }
    }

    #[test]
    fn arrows_at_the_end_are_not_read() {
        for (text, want) in [
            (" English › ", "English"),
            ("More > →❯", "More"),
            ("a > b", "a > b"),
            ("›", "›"),
            ("› ›", "›"),
            (" \n", ""),
        ] {
            assert_eq!(trimmed(text), want, "{text}");
        }
    }

    #[test]
    fn a_row_is_named_by_its_first_part_unless_it_has_a_label() {
        let named = |parts: &[&str], label: &str| {
            let mut row = Content {
                parts: parts.iter().map(|part| part.to_string()).collect(),
                ..Content::default()
            };
            row.named(label.into())
        };
        let words = |parts: &[&str]| {
            parts
                .iter()
                .map(|part| part.to_string())
                .collect::<Vec<_>>()
        };
        let row = ["Sound", "Note", "›"];
        assert_eq!(named(&row, ""), ("Sound".into(), words(&["Note", "›"])));
        assert_eq!(named(&row, "Alerts"), ("Alerts".into(), Vec::new()));
        assert_eq!(named(&[], ""), (String::new(), Vec::new()));
    }

    #[test]
    fn a_state_is_a_flag_a_number_or_the_text_of_one() {
        use crate::{
            binary::Constants,
            model::Value,
            values::{Arena, Values},
        };
        let c = Constants::default();
        let mut a = Arena::default();
        let [one, zero, ten, empty] = ["1", "0", "10", ""].map(|text| a.push_text(text).unwrap());
        let v = Values {
            constants: &c,
            arena: &a,
        };
        for (value, on, words) in [
            (Value::Null, None, None),
            (Value::Bool(false), Some(false), None),
            (Value::Int(1), Some(true), None),
            (one, Some(true), None),
            (zero, Some(false), None),
            (ten, Some(true), Some("10")),
            (empty, Some(false), Some("")),
        ] {
            assert_eq!(
                super::super::spoken_state(v, value, None).unwrap(),
                (on, words.map(str::to_owned)),
                "{value:?}"
            );
            let text = super::super::as_string(v, value).unwrap();
            for selected in [true, false] {
                assert_eq!(
                    super::super::spoken_state(v, value, Some(selected)).unwrap(),
                    (Some(selected), text.clone()),
                    "{value:?}"
                );
            }
        }
    }
}
