#![forbid(unsafe_code)]

use loom_tools::{Value, check::Environment, json, protocol::Fields, runner, runner::drive};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("loom-inspected-tree-{}-{id}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn screen(&self, source: &str, [width, height]: [u32; 2]) -> PathBuf {
        let path = self.0.join("scene.loom");
        fs::write(&path, source).unwrap();
        fs::write(
            path.with_extension("mock.json"),
            format!(r#"{{"width": {width}, "height": {height}}}"#),
        )
        .unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn asked(source: &str, size: [u32; 2], options: &[&str]) -> Result<Vec<Value>, String> {
    let folder = Folder::new();
    let path = folder.screen(source, size);
    let arguments = [path.to_str().unwrap(), "--json"]
        .into_iter()
        .chain(options.iter().copied());
    let arguments: Vec<_> = arguments.map(String::from).collect();
    let reply = json::parse(&drive::tree(&arguments, runner::Fonts::Fixed)?).unwrap();
    Ok(reply.field("elements").as_list().unwrap().to_vec())
}

fn tree(source: &str, options: &[&str]) -> Vec<Value> {
    asked(source, [100, 80], options).unwrap()
}

fn row(source: &str, id: &str, question: &str) -> Value {
    let rows = tree(source, &["--element", id, "--question", question]);
    assert_eq!(rows.len(), 1);
    rows.into_iter().next().unwrap()
}

fn words(value: &Value) -> Vec<&str> {
    value
        .as_list()
        .unwrap_or_default()
        .iter()
        .map(|word| word.as_str().unwrap())
        .collect()
}

fn outline(rows: &[Value]) -> Vec<String> {
    let name = |row: &Value| row.string("id").or(row.string("kind")).unwrap().to_owned();
    rows.iter()
        .map(|row| format!("{} {}", row.integer("depth").unwrap(), name(row)))
        .collect()
}

fn feed(x: i32, look: &str) -> String {
    format!(
        r#"ScrollView {{
    VStack(spacing: 0, alignment: .leading) {{
        Text("r").frame(width: 20, height: 10).offset(x: {x}, y: 5).id("row")
    }}.frame(width: 40, height: 25, alignment: .topLeading).clip().id("box")
}}.frame(width: 100, height: 80).id("feed"){look}"#
    )
}

#[test]
fn a_row_names_the_views_that_clip_it_and_tells_whether_it_is_seen() {
    for (x, clips, visible, offscreen) in [
        (30, &["box"][..], true, false),
        (50, &["box"], false, false),
        (130, &["viewport", "box", "feed"], false, true),
    ] {
        let row = row(&feed(x, ""), "row", "clip?");
        assert_eq!(words(row.field("clippedBy")), clips, "{x}");
        assert_eq!(row.field("visible"), &Value::Bool(visible), "{x}");
        assert_eq!(row.field("offscreen").is_truthy(), offscreen, "{x}");
        assert_eq!(
            row.string("why"),
            Some(format!("Clipped by {}", clips.join(", ")).as_str())
        );
    }
    assert_eq!(
        row(&feed(0, ".opacity(0)"), "row", "clip?").field("visible"),
        &Value::Bool(false)
    );
}

#[test]
fn a_question_chooses_what_is_told_about_a_row() {
    let source = r##"VStack { VStack { Text("row").foreground("#0080ff").frame(width: 50, height: 12).id("row") }.id("inside") }.id("outer")"##;
    let color = row(source, "row", "Which COLOUR?");
    assert_eq!(color.field("style").string("foreground"), Some("#0080FFFF"));
    let from = color.field("style").string("foregroundFrom").unwrap();
    assert_eq!(
        color.string("why"),
        Some(format!("foreground from {from}").as_str())
    );
    for absent in ["layout", "focused", "measurement"] {
        assert_eq!(color.field(absent), &Value::Null, "{absent}");
    }
    let place = row(source, "row", "What size?");
    let parents: Vec<_> = place
        .field("layout")
        .field("containers")
        .as_list()
        .unwrap()
        .iter()
        .map(|parent| parent.string("parent").unwrap())
        .collect();
    assert_eq!(parents, ["inside", "outer"]);
    assert_eq!(
        place.string("why"),
        Some("fixed 50.0 × fixed 12.0 in inside")
    );
    assert_ne!(place.field("source"), &Value::Null);
    let all = tree(source, &["--element", "row"]);
    assert_eq!(
        all[0]
            .field("layout")
            .field("containers")
            .as_list()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_text_is_measured_inside_its_padding_against_its_line_limit() {
    let measured = |text: &str| {
        let source = format!(
            r#"VStack {{ Text("{text}").padding(4).frame(width: 50, height: 20).lineLimit(1).id("row") }}"#
        );
        row(&source, "row", "truncated?")
    };
    for (text, width, cut) in [
        ("row", 21., false),
        ("a longer row", 84., true),
        ("a\\nb", 7., true),
    ] {
        let row = measured(text);
        let measurement = row.field("measurement");
        assert_eq!(
            measurement.field("fullWidth").as_double(),
            Some(width),
            "{text}"
        );
        assert_eq!(
            measurement.field("availableWidth").as_double(),
            Some(42.),
            "{text}"
        );
        assert_eq!(measurement.field("truncated"), &Value::Bool(cut), "{text}");
        let why = if cut {
            "Text exceeds the available width at the configured line limit."
        } else {
            "No clipping or truncation detected."
        };
        assert_eq!(row.string("why"), Some(why), "{text}");
    }
}

fn secure_fields() -> String {
    format!(
        r#"state pin = "sample-code"
state name = "{}"
VStack {{
    TextField("Code", text: $pin).secure().accessibility(label: "private label").id("field")
    Text("Sample").accessibility(label: pin).id("caption")
    TextField("Name", text: $name).id("name")
}}"#,
        "x".repeat(300)
    )
}

#[test]
fn secrets_stay_out_of_the_tree_and_a_long_text_is_cut() {
    let rows = tree(&secure_fields(), &[]);
    let found = |id: &str| {
        rows.iter()
            .find(|row| row.string("id") == Some(id))
            .unwrap()
    };
    let (field, caption, name) = (found("field"), found("caption"), found("name"));
    assert_eq!(field.field("secure"), &Value::Bool(true));
    assert_eq!(field.string("text"), Some("<redacted>"));
    assert_eq!(
        (field.field("value"), field.field("label")),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(caption.string("label"), Some("<redacted>"));
    assert_eq!(name.string("text").unwrap().len(), 256);
    assert_ne!(name.field("value"), &Value::Null);
}

const NESTED: &str = r#"VStack {
    if true { Text("a").id("a") }
    VStack { Text("b").id("b") Text("c").hidden(true).id("c") }.id("box")
    Text("d").opacity(0.5).onTap { }.id("d")
}.id("root")"#;

#[test]
fn the_tree_leaves_out_the_levels_that_draw_nothing_themselves() {
    let rows = tree(NESTED, &[]);
    assert_eq!(
        outline(&rows),
        ["0 root", "1 a", "1 box", "2 b", "2 c", "1 d"]
    );
    assert_eq!(rows[5].field("tappable"), &Value::Bool(true));
}

#[test]
fn one_element_is_found_by_its_id_or_path_and_a_question_stops_at_it() {
    let found = tree(NESTED, &["--element", "box"]);
    assert_eq!(outline(&found), ["0 box", "1 b", "1 c"]);
    let path = found[0].string("path").unwrap();
    assert_eq!(
        outline(&tree(NESTED, &["--element", path])),
        ["0 box", "1 b", "1 c"]
    );
    assert_eq!(
        outline(&tree(NESTED, &["--element", "box", "--question", "size?"])),
        ["0 box"]
    );
    assert!(asked(NESTED, [100, 80], &["--element", "nope"]).is_err());
}

#[test]
fn a_spent_budget_marks_the_last_row() {
    let source = r#"VStack { for i in range(40) { Text("row \(i)").id("r\(i)") } }.id("root")"#;
    let short = tree(source, &["--tokens", "256"]);
    assert!(short.len() > 1 && short.len() < 41, "{}", short.len());
    assert_eq!(short.last().unwrap().field("more"), &Value::Bool(true));
    assert_eq!(short[0].field("more"), &Value::Null);
    let whole = tree(source, &["--tokens", "64000"]);
    assert_eq!(whole.len(), 41);
    assert_eq!(whole[40].field("more"), &Value::Null);
}

fn tapped(view: &str) -> String {
    let folder = Folder::new();
    let path = folder.screen(view, [300, 200]);
    fs::write(
        path.with_extension("test.loom"),
        r#"test "tap" { tap("row") }"#,
    )
    .unwrap();
    runner::run(&path, &Environment::default(), None, None)
        .unwrap()
        .summary()
}

#[test]
fn a_view_that_is_out_of_reach_is_described_with_its_place() {
    let placed = |frame: &str, y: &str| {
        format!(
            r#"ZStack(alignment: .topLeading) {{ Rect(){frame}{y}.onTap {{ }}.id("row") }}.fillWidth().fillHeight()"#
        )
    };
    let size = |width: u32, height: u32| format!(".frame(width: {width}, height: {height})");
    let between = r#"ZStack(alignment: .topLeading) {
    ScrollView {
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 10, height: 40).offset(y: 40).onTap { }.id("row")
        }.frame(width: 50, height: 50, alignment: .topLeading).clip().offset(y: -60).id("box")
    }.frame(width: 100, height: 40).offset(y: 60).id("list")
}.fillWidth().fillHeight()"#;
    let nearest = r#"ZStack(alignment: .topLeading) {
    ScrollView {
        ZStack(alignment: .topLeading) {
            Rect().frame(width: 10, height: 10).offset(y: 150).onTap { }.id("row")
        }.frame(width: 50, height: 50, alignment: .topLeading).clip().id("box")
    }.frame(width: 100, height: 100).id("list")
}.fillWidth().fillHeight()"#;
    for (view, reason) in [
        (
            placed(&size(0, 9), ".offset(x: 5, y: 6)"),
            "it has no size (x 5, y 6, 0×9)",
        ),
        (
            placed(&size(30, 20), ".offset(x: 0, y: 900)"),
            "it is outside the 300×200 viewport (x 0, y 900, 30×20); ",
        ),
        (
            placed(&size(30, 20), ".offset(x: 0, y: pow(10.0, 300))"),
            "it is outside the 300×200 viewport (x 0, y 1000000, 30×20); ",
        ),
        (
            nearest.into(),
            "it is clipped by #box (x 0, y 150, 10×10); ",
        ),
        (between.into(), "it is not visible (x 0, y 40, 10×40)"),
        (
            r#"VStack { Text("a").id("row") }"#.into(),
            "it does not respond to taps",
        ),
        (
            r#"VStack { Text("a").hidden(true).id("row") }"#.into(),
            "it is hidden or fully transparent",
        ),
    ] {
        let summary = tapped(&view);
        assert!(summary.starts_with("0 passed, 1 failed"), "{summary}");
        assert!(summary.contains(reason), "{summary}");
    }
    let whole = tapped(&placed(&size(20, 20), ".offset(x: 10, y: 10)"));
    assert!(whole.starts_with("1 passed"), "{whole}");
    let disabled = tapped(r#"VStack { Button("a").disabled(true).id("row") }"#);
    assert!(!disabled.contains("does not respond"), "{disabled}");
}
