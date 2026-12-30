#![forbid(unsafe_code)]

use loom_compiler::{NodeKind, PropKey};

#[test]
fn kinds_and_properties_have_the_names_of_the_language() {
    assert_eq!(NodeKind::named("Physics"), Some(NodeKind::Zstack));
    assert_eq!(NodeKind::named("LazyVGrid"), Some(NodeKind::List));
    assert_eq!(NodeKind::named("Pager"), Some(NodeKind::Hscroll));
    assert_eq!(NodeKind::named("Text\0x"), None);
    assert_eq!(PropKey::aliases().len(), 24);
    for &(alias, key) in PropKey::aliases() {
        assert_eq!(PropKey::named(alias), Some(key), "{alias}");
    }
    let hidden = [
        PropKey::MenuPoint,
        PropKey::TapPoint,
        PropKey::HoverPoint,
        PropKey::RowHeight,
        PropKey::ChangeOf,
        PropKey::OnChangeOf,
        PropKey::GreyTint,
        PropKey::SecretFormat,
        PropKey::ScrollBinding,
        PropKey::GeometryBinding,
    ];
    for key in PropKey::ALL.iter().copied().filter(|&key| (key as u16) < 1024) {
        assert_eq!(PropKey::named(key.name()), (!hidden.contains(&key)).then_some(key), "{key:?}");
    }
}
