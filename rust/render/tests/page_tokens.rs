#![forbid(unsafe_code)]
use loom_compiler::{Options, libraries::Libraries};
use loom_runtime::{
    access::AccessHost,
    display::Rgba,
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::Trust,
    page::{Page, Surface},
};

struct Host;

impl AccessHost for Host {}
impl TextHost for Host {
    fn text(&mut self, _: TextItem<'_>, _: f64) -> TextAnswer {
        TextAnswer {
            size: Size::default(),
            reusable: true,
        }
    }

    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn worn(meta: &str, names: [&str; 2]) -> [Rgba; 2] {
    let options = Options {
        trust: loom_compiler::Trust::App,
        prelude: None,
        libraries: &Libraries::standard(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let source = format!("{meta}\nText(\"page\")");
    let compiled = loom_compiler::compile(&source, &options)
        .unwrap_or_else(|error| panic!("{error:?}\n{source}"));
    let bytes = compiled.document.encoded().unwrap();
    let page =
        Page::open_owned(&bytes, Trust::App, &[], &[], Surface::default(), &mut Host).unwrap();
    names.map(|name| page.snapshot().unwrap().layout.theme.token(name))
}

#[test]
fn the_tokens_of_a_page_keep_their_order_and_leave_out_what_is_no_color() {
    let names = ["accent", "surface"];
    let plain = worn("", names);
    for bad in [r#""nope@""#, r#""clear""#, r#""none""#, "4", "nil"] {
        let tokens = format!(r##"["accent": "#ff0000", "surface": {bad}]"##);
        let found = worn(&format!("meta tokens = {tokens}"), names);
        assert_eq!(found, [[1., 0., 0., 1.], plain[1]], "{bad}");
        let state = format!(
            "{}\nstate palette = {tokens}",
            r##"meta tokens = ["accent": "#0000ff"]
meta tokensState = "palette""##
        );
        assert_eq!(worn(&state, names), found, "{bad}");
    }
    let empty = "meta tokens = [\"accent\": \"red\"]\nmeta tokensState = \"palette\"\nstate palette = [\"accent\": \"#00ff00\"]";
    assert_eq!(worn(empty, names)[0], [0., 1., 0., 1.]);
    assert_eq!(
        worn(
            "meta tokens = []\nmeta tokensState = \"palette\"\nstate palette = nil",
            names
        ),
        plain
    );
}
