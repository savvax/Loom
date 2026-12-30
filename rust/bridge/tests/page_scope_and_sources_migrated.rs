#![forbid(unsafe_code)]

use loom_compiler::{
    Options, PropKey, Trust as CompileTrust, compile,
    libraries::{Libraries, Library},
};
use loom_runtime::{
    access::AccessHost,
    binary::DecodeProfile,
    document::decode,
    environment::Environment,
    host::{Binding, Effect, Kind, SourceHost},
    layout::{
        box_model::Size,
        engine::TextAnswer,
        page::{TextHost, TextItem},
    },
    model::{SlotId, Trust, Value},
    page::{Page, Surface},
    session::{Event, Input, Session},
    values::{Result as RuntimeResult, Values},
};
use std::collections::HashMap;
use std::sync::Mutex;

struct PlainHost;
impl AccessHost for PlainHost {}
impl TextHost for PlainHost {
    fn text(&mut self, item: TextItem<'_>, max_width: f64) -> TextAnswer {
        TextAnswer {
            size: Size {
                width: (item.text.len() as f64 * 7.0).min(max_width),
                height: 16.0,
            },
            reusable: true,
        }
    }
    fn image(&mut self, _: &str) -> Size {
        Size::default()
    }
}

fn compile_with(source: &str, libraries: &Libraries) -> Vec<u8> {
    compile_for(CompileTrust::App, source, libraries)
}

fn compile_for(trust: CompileTrust, source: &str, libraries: &Libraries) -> Vec<u8> {
    let options = Options {
        trust,
        prelude: None,
        libraries,
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    compile(source, &options).unwrap().document.encoded().unwrap()
}

fn feed_libraries(func: &str, arg: &str) -> Libraries {
    let mut libraries = Libraries::standard();
    libraries.declare(
        Library::from_json(&format!(
            r#"{{"name":"feed","summary":"","functions":[{{"name":"{func}","parameters":["{arg}"],"kind":"source","summary":""}}]}}"#
        ))
        .unwrap(),
    );
    libraries
}

#[test]
fn headless_page_reads_the_updated_tree_and_calls_its_library() {
    let mut libraries = Libraries::standard();
    libraries.declare(
        Library::from_json(
            r#"{"name":"api","summary":"","functions":[{"name":"save","parameters":["value"],"kind":"action","summary":""}]}"#,
        )
        .unwrap(),
    );
    let bytes = compile_with(
        "import api\nstate n = 1\nText(str(n)).id(\"label\")\non add() { n += 1; api.save(n) }",
        &libraries,
    );
    let binding = Binding {
        name: "api.save",
        kind: Kind::Action,
        access: Trust::Untrusted,
        min_arguments: 1,
        max_arguments: 1,
        replies: &[],
    };
    let mut session = Session::open_with_host(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[(SlotId(0), Input::Int(5))],
        &[binding],
    )
    .unwrap();
    let label_text = |session: &Session<'_>| -> String {
        session
            .instances()
            .iter()
            .find_map(|inst| {
                let props = inst.properties.slice(session.properties()).unwrap();
                let matches = props.iter().any(|p| {
                    p.key == PropKey::Id as u16
                        && matches!(p.value, Value::String(id) if session.values().string(id).unwrap() == "label")
                });
                if !matches {
                    return None;
                }
                props.iter().find_map(|p| {
                    if p.key == PropKey::Text as u16 {
                        Some(session.values().text(p.value).unwrap())
                    } else {
                        None
                    }
                })
            })
            .unwrap()
    };
    assert_eq!(label_text(&session), "5");
    session.step(&[Event::Handler("add", &[])]).unwrap();
    assert_eq!(label_text(&session), "6");
    assert_eq!(session.state()[0], Value::Int(6));
    assert!(session.effects().iter().any(|effect| matches!(
        effect,
        Effect::Action { function, args, .. }
            if session.values().string(session.document().functions[*function as usize]).ok() == Some("api.save")
                && args == &[Value::Int(6)]
    )));
}

#[test]
fn step_reads_the_frame_after_a_scheduled_action() {
    let bytes = compile_with(
        "state h = 10\nVStack { Rect().height(h).id(\"box\") }\non run() { after(2) { h = 20 } }",
        &Libraries::standard(),
    );
    let surface = Surface {
        viewport: Size {
            width: 90.0,
            height: 40.0,
        },
        ..Surface::default()
    };
    let mut host = PlainHost;
    let mut page = Page::open_bytes(&bytes, Trust::App, &[], &[], surface, &mut host).unwrap();
    let box_height = |page: &Page<'_>| -> f64 {
        let snap = page.snapshot().unwrap();
        let idx = snap
            .session
            .instances()
            .iter()
            .position(|inst| {
                inst.properties
                    .slice(snap.session.properties())
                    .unwrap()
                    .iter()
                    .any(|p| {
                        p.key == PropKey::Id as u16
                            && matches!(p.value, Value::String(id) if snap.session.values().string(id).unwrap() == "box")
                    })
            })
            .unwrap();
        snap.layout.layout.tree.nodes[idx].frame.height
    };
    page.step(&[Event::Handler("run", &[])], &[], surface, &mut host)
        .unwrap();
    page.step(&[Event::Clock(1.0)], &[], surface, &mut host)
        .unwrap();
    assert_eq!(box_height(&page), 10.0);
    page.step(&[Event::Clock(2.0)], &[], surface, &mut host)
        .unwrap();
    assert_eq!(box_height(&page), 20.0);
}

#[test]
fn standalone_actions_and_reads_use_one_page() {
    let bytes = compile_with(
        "state n = 1\nRect().height(n)\non add() { n = n + 1 }",
        &Libraries::standard(),
    );
    let mut session =
        Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    session.step(&[Event::Handler("add", &[])]).unwrap();
    assert_eq!(session.state()[0], Value::Int(2));
    session
        .step(&[Event::Set(SlotId(0), Input::Int(3))])
        .unwrap();
    assert_eq!(session.state()[0], Value::Int(3));
}

#[test]
fn a_source_follows_another_source_when_everything_changed_before_the_update() {
    let libraries = feed_libraries("double", "value");
    let bytes = compile_with(
        r#"
import feed
state page = 1
state details = 0 from feed.double(summary)
state summary = 0 from feed.double(page)
Text(str(details))
"#,
        &libraries,
    );

    struct DoubleHost {
        generations: Mutex<HashMap<i64, u64>>,
    }
    impl SourceHost for DoubleHost {
        fn initial(
            &self,
            _name: &str,
            _values: Values<'_>,
            args: &[Value],
        ) -> RuntimeResult<Option<Input<'_>>> {
            let n = match args[0] {
                Value::Int(n) => n,
                _ => 0,
            };
            Ok(Some(Input::Int(n * 2)))
        }
    }

    let host = DoubleHost {
        generations: Mutex::new(HashMap::new()),
    };
    let binding = Binding {
        name: "feed.double",
        kind: Kind::Source,
        access: Trust::Untrusted,
        min_arguments: 1,
        max_arguments: 1,
        replies: &[],
    };
    let mut session = Session::open_with_environment(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[],
        &[binding],
        Environment::default().with_source_host(&host),
    )
    .unwrap();
    for effect in session.effects() {
        if let Effect::Subscribe {
            generation,
            args,
            ..
        } = effect
        {
            if let Some(Value::Int(arg)) = args.first().copied() {
                host.generations.lock().unwrap().insert(arg, *generation);
            }
        }
    }
    assert_eq!(session.state()[1], Value::Int(4));

    let gen_two = *host.generations.lock().unwrap().get(&2).unwrap();
    let gen_one = *host.generations.lock().unwrap().get(&1).unwrap();
    session
        .step(&[
            Event::Source {
                slot: SlotId(1),
                generation: gen_two,
                value: Input::Int(100),
            },
            Event::Source {
                slot: SlotId(2),
                generation: gen_one,
                value: Input::Int(7),
            },
            Event::Set(SlotId(0), Input::Int(5)),
        ])
        .unwrap();
    assert_eq!(session.state()[2], Value::Int(10));
    assert_eq!(session.state()[1], Value::Int(20));
}

#[test]
fn a_value_dropped_with_its_source_still_arrives_from_the_next_one() {
    let libraries = feed_libraries("watch", "query");
    let bytes = compile_with(
        r#"
import feed
state query = "a"
state rows = [] from feed.watch(query)
ScrollView { List { for row in rows key row.id { Text(row.title).frame(height: 20) } } }
"#,
        &libraries,
    );
    let binding = Binding {
        name: "feed.watch",
        kind: Kind::Source,
        access: Trust::Untrusted,
        min_arguments: 1,
        max_arguments: 1,
        replies: &[],
    };
    let mut session = Session::open_with_host(
        decode(&bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[],
        &[binding],
    )
    .unwrap();
    let first_gen = match session.effects()[0] {
        Effect::Subscribe { generation, .. } => generation,
        ref other => panic!("expected subscribe, got {other:?}"),
    };
    let row_one = [("id", Input::Int(1)), ("title", Input::Text("One"))];
    let rows = [Input::Record(&row_one)];

    session
        .step(&[Event::Set(SlotId(0), Input::Text("b"))])
        .unwrap();
    let second_gen = match session.effects()[0] {
        Effect::Subscribe { generation, .. } => generation,
        ref other => panic!("expected subscribe, got {other:?}"),
    };
    assert_ne!(first_gen, second_gen);

    session
        .step(&[Event::Source {
            slot: SlotId(1),
            generation: first_gen,
            value: Input::List(&rows),
        }])
        .unwrap();
    let Value::List(empty_range) = session.state()[1] else {
        panic!("expected list");
    };
    assert_eq!(empty_range.count, 0);

    session
        .step(&[Event::Source {
            slot: SlotId(1),
            generation: second_gen,
            value: Input::List(&rows),
        }])
        .unwrap();
    let Value::List(filled_range) = session.state()[1] else {
        panic!("expected list");
    };
    assert_eq!(filled_range.count, 1);
    let item = session.values().list(filled_range).unwrap()[0];
    assert_eq!(session.values().lookup(item, "id").unwrap(), Value::Int(1));
    assert_eq!(
        session
            .values()
            .text(session.values().lookup(item, "title").unwrap())
            .unwrap(),
        "One"
    );
}

struct FirstArgument;
impl SourceHost for FirstArgument {
    fn initial(&self, _: &str, _: Values<'_>, args: &[Value]) -> RuntimeResult<Option<Input<'_>>> {
        Ok(Some(match args.first() {
            Some(&Value::Int(n)) => Input::Int(n),
            _ => Input::Int(-1),
        }))
    }
}

fn probe_page(bytes: &[u8]) -> Session<'_> {
    let binding = Binding {
        name: "probe.watch",
        kind: Kind::Source,
        access: Trust::Untrusted,
        min_arguments: 1,
        max_arguments: 2,
        replies: &[],
    };
    Session::open_with_environment(
        decode(bytes, DecodeProfile::Bundled).unwrap(),
        Trust::App,
        &[],
        &[binding],
        Environment::default().with_source_host(&FirstArgument),
    )
    .unwrap()
}

fn probe_libraries() -> Libraries {
    let mut libraries = Libraries::standard();
    libraries.declare(
        Library::from_json(
            r#"{"name":"probe","summary":"test","functions":[{"name":"watch","parameters":["a","b"],"optional":1,"kind":"source","summary":"test source"}]}"#,
        )
        .unwrap(),
    );
    libraries
}

fn subscribed(session: &Session<'_>) -> Vec<Vec<Value>> {
    let started = session.effects().iter().filter_map(|effect| match effect {
        Effect::Subscribe { args, .. } => Some(args.clone()),
        _ => None,
    });
    started.collect()
}

fn set(session: &mut Session<'_>, slot: u32, value: Input<'_>) -> Vec<Vec<Value>> {
    session.step(&[Event::Set(SlotId(slot), value)]).unwrap();
    subscribed(session)
}

#[test]
fn an_argument_change_resubscribes_and_an_unchanged_one_does_not() {
    use Value::{Bool, Int};
    let bytes = compile_for(
        CompileTrust::Untrusted,
        "import probe\nstate run = 0\nstate n = 1\nstate other = 0\nstate v = 0 from probe.watch(run, n > 5)\nText(\"\\(v) \\(other)\")",
        &probe_libraries(),
    );
    let mut session = probe_page(&bytes);
    assert_eq!(subscribed(&session), [[Int(0), Bool(false)]]);
    assert_eq!(session.state()[3], Int(0));
    assert!(set(&mut session, 2, Input::Int(7)).is_empty());
    assert!(set(&mut session, 1, Input::Int(2)).is_empty());
    assert_eq!(set(&mut session, 0, Input::Int(1)), [[Int(1), Bool(false)]]);
    assert_eq!(session.state()[3], Int(1));
    assert_eq!(session.active_subscriptions(), 1);
    assert_eq!(set(&mut session, 1, Input::Int(9)), [[Int(1), Bool(true)]]);
    assert_eq!(session.active_subscriptions(), 1);
    assert_eq!(session.suspend_sources().len(), 1);
    assert_eq!(session.active_subscriptions(), 0);
}

#[test]
fn constant_arguments_are_never_read_again() {
    let bytes = compile_for(
        CompileTrust::Untrusted,
        "import probe\nstate x = 0\nstate v = 0 from probe.watch(3)\nText(\"\\(v) \\(x)\")",
        &probe_libraries(),
    );
    let mut session = probe_page(&bytes);
    assert_eq!(subscribed(&session), [[Value::Int(3)]]);
    let evaluations = session.evaluations();
    for i in 1..=50 {
        assert!(set(&mut session, 0, Input::Int(i)).is_empty());
    }
    assert_eq!(session.evaluations() - evaluations, 50);
}

#[test]
fn a_clock_that_pauses_goes_on_or_restarts_is_asked_for_with_its_new_arguments() {
    use Value::{Bool, Int};
    for (source, first) in [("time.tick(33, 0, run, on)", vec![Int(33), Int(0)]), ("time.frame(60, run, on)", vec![Int(60)])] {
        let bytes = compile_for(
            CompileTrust::Untrusted,
            &format!("import time\nstate run = 0\nstate on = true\nstate t = 0 from {source}\nText(\"\\(t)\")"),
            &Libraries::standard(),
        );
        let binding = Binding {
            name: source.split('(').next().unwrap(),
            kind: Kind::Source,
            access: Trust::Untrusted,
            min_arguments: 0,
            max_arguments: 4,
            replies: &[],
        };
        let document = decode(&bytes, DecodeProfile::Bundled).unwrap();
        let mut session = Session::open_with_host(document, Trust::App, &[], &[binding]).unwrap();
        let asked = |run, on| vec![[&first[..], &[Int(run), Bool(on)]].concat()];
        assert_eq!(subscribed(&session), asked(0, true));
        let generation = |session: &Session<'_>| match session.effects() {
            [Effect::Subscribe { generation, .. }] => *generation,
            other => panic!("{other:?}"),
        };
        let count = |session: &mut Session<'_>, generation, n| {
            session.step(&[Event::Source { slot: SlotId(2), generation, value: Input::Int(n) }]).unwrap();
            session.state()[2]
        };
        let running = generation(&session);
        assert_eq!(count(&mut session, running, 3), Int(3));
        assert_eq!(set(&mut session, 1, Input::Bool(false)), asked(0, false));
        assert_eq!(count(&mut session, running, 4), Int(3));
        assert_eq!(set(&mut session, 1, Input::Bool(true)), asked(0, true));
        assert_eq!(session.state()[2], Int(3));
        let resumed = generation(&session);
        assert_eq!(count(&mut session, resumed, 4), Int(4));
        assert_eq!(set(&mut session, 0, Input::Int(1)), asked(1, true));
        let restarted = generation(&session);
        assert_eq!(count(&mut session, restarted, 0), Int(0));
        session.step(&[Event::Set(SlotId(1), Input::Bool(false)), Event::Set(SlotId(0), Input::Int(2))]).unwrap();
        assert_eq!(subscribed(&session), asked(2, false));
        assert_eq!(session.active_subscriptions(), 1);
        session.suspend_sources();
        assert_eq!(session.active_subscriptions(), 0);
    }
}

#[test]
fn a_repeated_action_keeps_its_pace_and_skips_what_was_missed() {
    let bytes = compile_with(
        "state ticks = 0\nstate clock = \"\"\non start() { clock = every(0.04) { ticks += 1 } }\non stop() { clock.cancel() }\nText(\"\\(ticks)\")",
        &Libraries::standard(),
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    session.step(&[Event::Handler("start", &[])]).unwrap();
    let mut now = 0.0;
    let mut advance = |session: &mut Session<'_>, seconds| {
        now += seconds;
        session.step(&[Event::WindowClock(now)]).unwrap();
        session.state()[0]
    };
    let mut ticks = Value::Null;
    for _ in 0..48 {
        ticks = advance(&mut session, 1.0 / 60.0);
    }
    assert_eq!(ticks, Value::Int(20));
    assert_eq!(advance(&mut session, 10.0), Value::Int(21));
    assert_eq!(advance(&mut session, 0.04), Value::Int(22));
    session.step(&[Event::Handler("stop", &[])]).unwrap();
    assert_eq!(session.next_deadline(), None);
}

#[test]
fn a_repeated_action_stops_in_its_own_block() {
    let bytes = compile_with(
        "state ticks = 0\nstate clock = \"\"\non start() { clock = every(0.1) { ticks += 1; clock.cancel() } }\nText(\"\\(ticks)\")",
        &Libraries::standard(),
    );
    let mut session = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    session.step(&[Event::Handler("start", &[])]).unwrap();
    for now in [0.1, 0.2] {
        session.step(&[Event::WindowClock(now)]).unwrap();
        assert_eq!(session.state()[0], Value::Int(1));
        assert_eq!(session.next_deadline(), None);
    }
}
