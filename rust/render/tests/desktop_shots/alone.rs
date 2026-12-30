use crate::{desktop_input::Screen, picture::Picture, pointer::surface};

const CLEAR: [u8; 4] = [0; 4];
const BLUE: [u8; 4] = [255, 0, 0, 255];
const RED: [u8; 4] = [0, 0, 255, 255];
const ART: &str = r##"ZStack(alignment: .topLeading) { Rect().fill("#0000ff").frame(width: 2, height: 2) }.frame(width: 4, height: 2).id("art")"##;
const CARD: &str = r##"ZStack(alignment: .topLeading) {
    Rect().fill("#ff0000")
    Rect().fill("#0000ff").frame(width: 6, height: 6).opacity(0.5)
    Rect().fill("#ffffff").frame(width: 4, height: 4).offset(x: 9, y: 2).shadow(color: "#000000", radius: 2, opacity: 0.5)
    Circle().fill("#00ff00").frame(width: 8, height: 8).offset(x: 8, y: 8)
    Rect().gradient(type: "conic", colors: ["#ff0000", "#0000ff"], startAngle: 0).frame(width: 3, height: 3).offset(x: 6, y: 6)
    Path("M0 0 L12 6 L0 12 Z").fill("#ffff00").frame(width: 12, height: 12).offset(x: -4, y: 6)
    ZStack { Rect().fill("#00ffff").frame(width: 12, height: 12) }.frame(width: 4, height: 4).cornerRadius(2).clip().offset(x: 1, y: 11)
}.frame(width: 16, height: 16).cornerRadius(4).clip().id("card")"##;

fn within(art: &str, parent: &str) -> Screen {
    let page = format!(
        "ZStack(alignment: .topLeading) {{ ZStack(alignment: .topLeading) {{ {art} }}{parent} }}.frame(width: 20, height: 12)"
    );
    Screen::open(&page, surface(20., 12.))
}

fn alone(art: &str, parent: &str, id: &str) -> Picture {
    let mut screen = within(art, parent);
    let identity = screen.identity(id);
    screen.alone(identity, 1.).unwrap()
}

fn art() -> Picture {
    Picture { width: 4, pixels: vec![BLUE, BLUE, CLEAR, CLEAR, BLUE, BLUE, CLEAR, CLEAR] }
}

#[test]
fn an_element_alone_comes_without_the_colour_of_its_parent() {
    let parent = r##".frame(width: 10, height: 6).background("#ff0000")"##;
    let page = within(ART, parent).picture_at(1.);
    assert_eq!((page.pixels[0], page.pixels[2], page.pixels[9], page.pixels[10]), (BLUE, RED, RED, CLEAR));
    assert_eq!(alone(ART, parent, "art"), art());
}

#[test]
fn a_moved_turned_or_scaled_ancestor_does_not_move_the_picture_of_an_element_alone() {
    for moved in [".offset(x: 7, y: 9)", ".rotation(30)", ".scale(2)", ".scale(x: -1, y: 1)", ".rotation(90).offset(x: 3, y: 1).scale(0.5)"] {
        assert_eq!(alone(ART, &format!(".frame(width: 10, height: 6){moved}"), "art"), art(), "{moved}");
    }
}

#[test]
fn a_clipping_or_masking_ancestor_does_not_cut_the_picture_of_an_element_alone() {
    let parents = [".frame(width: 1, height: 1).clip()", ".frame(width: 1, height: 1).cornerRadius(1).clip()", r#".frame(width: 10, height: 6).mask(path: "M0 0 H1 V1 H0 Z")"#];
    for parent in parents {
        let page = within(ART, parent).picture_at(1.);
        assert_eq!((page.pixels[1], page.pixels[20], page.pixels[21]), (CLEAR, CLEAR, CLEAR), "{parent}");
        assert_eq!(alone(ART, parent, "art"), art(), "{parent}");
    }
}

#[test]
fn a_faded_or_blurred_ancestor_does_not_fade_the_picture_of_an_element_alone() {
    for faded in [".opacity(0.25)", ".blur(3)", ".opacity(0)"] {
        assert_eq!(alone(ART, &format!(".frame(width: 10, height: 6){faded}"), "art"), art(), "{faded}");
    }
}

#[test]
fn an_element_alone_lies_at_the_origin_without_its_own_place_turn_and_opacity() {
    for own in [".offset(x: 7, y: 9)", ".rotation(30)", ".opacity(0.5)", ".opacity(0.5).rotation(30).offset(x: 7, y: 9)"] {
        assert_eq!(alone(&format!("{ART}{own}"), ".frame(width: 10, height: 6)", "art"), art(), "{own}");
    }
}

#[test]
fn an_element_alone_keeps_its_whole_subtree() {
    let whole = Screen::open(CARD, surface(16., 16.)).picture_at(1.);
    let parent = r##".frame(width: 10, height: 6).background("#ff0000").rotation(30).opacity(0.25).clip()"##;
    let card = alone(CARD, parent, "card");
    assert_eq!(card, whole);
    let at = |x: usize, y: usize| card.pixels[y * 16 + x];
    assert_eq!([at(0, 0), at(15, 15)], [CLEAR; 2]);
    assert_eq!([at(6, 15), at(3, 3), at(7, 3), at(10, 3)], [RED, [128, 0, 128, 255], [0, 0, 238, 255], [255; 4]]);
    assert_eq!([at(12, 12), at(2, 9), at(2, 13)], [[0, 255, 0, 255], [0, 191, 255, 255], [255, 255, 0, 255]]);
    assert_eq!([at(6, 6), at(7, 7), at(8, 8)], [[159, 0, 96, 255], RED, [32, 0, 223, 255]]);
    assert_eq!(card.pixels.len(), 256);
}

#[test]
fn an_element_alone_is_painted_at_the_scale_of_the_picture() {
    let mut screen = within(ART, ".frame(width: 10, height: 6)");
    let identity = screen.identity("art");
    let doubled = screen.alone(identity, 2.).unwrap();
    assert_eq!(doubled.width, 8);
    let row = [BLUE, BLUE, BLUE, BLUE, CLEAR, CLEAR, CLEAR, CLEAR];
    assert_eq!(doubled.pixels, [row; 4].concat());
}

#[test]
fn an_unknown_element_gives_no_picture() {
    let mut screen = within(ART, ".frame(width: 10, height: 6)");
    let identity = screen.identity("art");
    assert_eq!(screen.alone(identity ^ 0x5555_5555, 1.), None);
    assert_eq!(screen.alone(0, 1.), None);
    assert_eq!(screen.alone(identity, 1.), Some(art()));
}
