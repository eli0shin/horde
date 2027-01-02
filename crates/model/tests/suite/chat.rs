use crate::support;

use herdr_proto::methods::{ExecResult, MachineExec};
use herdr_proto::types::CoreInfo;
use herdr_proto::{ErrorKind, RpcError};
use model::chat::{
    self, Applied, Call, Conversation, Copy, Entry, Failure, Feed, Key, Known, Told, feed,
};
use model::{Effect, Event, Model, Token};
use serde_json::{Value, json};
use support::*;

const SESSION: &str = "019b7c1e-52aa-7c31-9d0e-3b1f6a2c8e47";
const LABEL: &str =
    "1 019b7c1e-52aa-7c31-9d0e-3b1f6a2c8e47 /home/eli/.local/state/pi-chat/4f1c9a02.sock";

fn examples() -> Value {
    serde_json::from_str(include_str!("../chat/protocol-examples.json")).unwrap()
}

fn named(part: &str, name: &str) -> Value {
    let all = examples();
    let steps = all[part].as_array().unwrap();
    let step = steps.iter().find(|s| s["name"].as_str() == Some(name));
    step.unwrap_or_else(|| panic!("no example {name:?}"))
        .clone()
}

fn ran(step: &Value) -> Result<ExecResult, RpcError> {
    Ok(ExecResult {
        code: step["code"].as_i64().map(|c| c as i32),
        stdout: step["stdout"].as_str().unwrap_or_default().to_owned(),
        ..Default::default()
    })
}

fn packed(answer: &Value) -> Result<ExecResult, RpcError> {
    use base64::Engine;
    use std::io::Write;
    let mut deflate =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    deflate.write_all(answer.to_string().as_bytes()).unwrap();
    Ok(ExecResult {
        code: Some(0),
        stdout: base64::engine::general_purpose::STANDARD.encode(deflate.finish().unwrap()),
        ..Default::default()
    })
}

fn refused(name: &str) -> Result<ExecResult, RpcError> {
    let answer = packed(&json!({"e": name, "m": "why"})).unwrap();
    Ok(ExecResult {
        code: Some(22),
        ..answer
    })
}

/// The list as the examples write it.
fn shows(conversation: &Conversation) -> Value {
    let live: Vec<&str> = conversation
        .live()
        .iter()
        .flat_map(|l| &l.texts)
        .map(|t| t.text.as_str())
        .collect();
    json!({
        "items": conversation.entries(),
        "live": live,
        "working": conversation.status().is_some_and(|s| s.working.is_some()),
    })
}

fn call_of(step: &Value) -> Option<Call> {
    let q = |key: &str| step["query"][key].as_str().map(str::to_owned);
    let size = || {
        Some((
            q("w")?.parse::<u32>().unwrap(),
            q("h")?.parse::<u32>().unwrap(),
        ))
    };
    Some(match step["call"].as_str()? {
        "new" => Call::New {
            have: q("h"),
            live: q("l"),
            status: q("t"),
            most: q("n").map(|n| n.parse().unwrap()),
            wait: q("wait").map_or(0, |w| w.parse().unwrap()),
        },
        "old" if q("n").is_none() => Call::Old {
            before: q("before")?,
            after: q("after"),
        },
        "open" => Call::Open {
            group: q("d")?,
            from: q("from"),
        },
        "full" => Call::Full(q("d")?),
        "pic" => Call::Picture {
            id: q("d")?,
            size: size()?,
        },
        "file" => Call::File(q("d")?),
        _ => return None,
    })
}

#[test]
fn a_label_says_where_the_feed_is() {
    let all = examples();
    assert_eq!(all["label"]["key"], chat::LABEL);
    for case in all["label"]["cases"].as_array().unwrap() {
        let value = case["value"].as_str().unwrap();
        let feed = Feed::parse(value);
        if case["invalid"] == true {
            assert_eq!(feed, None, "{value:?}");
            continue;
        }
        let feed = feed.unwrap_or_else(|| panic!("{value:?}"));
        assert_eq!(json!(feed.versions), case["versions"]);
        assert_eq!(json!(feed.session), case["session"]);
        assert_eq!(json!(feed.socket), case["socket"]);
        assert_eq!(feed.speaks(), feed.versions.contains(&1), "{value:?}");
    }
}

#[test]
fn every_call_is_the_one_in_the_examples() {
    let all = examples();
    let feed = Feed::parse(LABEL).unwrap();
    let mut seen = 0;
    for part in ["conversation", "away", "details", "other", "errors"] {
        for step in all[part].as_array().unwrap() {
            let Some(call) = call_of(step) else { continue };
            let exec = call.exec(&feed, Some("devbox"));
            assert_eq!(json!(exec.argv), step["argv"], "{}", step["name"]);
            assert_eq!(exec.on.as_deref(), Some("devbox"));
            if let Some(timeout) = step["timeout"].as_f64() {
                assert_eq!(exec.timeout, Some(timeout), "{}", step["name"]);
            }
            seen += 1;
        }
    }
    assert!(seen >= 20, "{seen}");
}

#[test]
fn a_parameter_is_percent_encoded() {
    let feed = Feed::parse(LABEL).unwrap();
    let exec = Call::Full("a b&c/é".into()).exec(&feed, None);
    assert_eq!(exec.argv[6], "http://pi/v1/full?d=a%20b%26c%2F%C3%A9");
}

#[test]
fn the_examples_conversation_shows_as_they_say() {
    let all = examples();
    for (part, mut conversation) in [
        ("conversation", Conversation::default()),
        (
            "away",
            serde_json::from_value(json!({
                "items": all["away"][0]["had"]["items"],
                "h": "10000007",
            }))
            .unwrap(),
        ),
    ] {
        for step in all[part].as_array().unwrap() {
            let name = step["name"].as_str().unwrap();
            let q = |key: &str| step["query"][key].as_str().map(str::to_owned);
            match step["call"].as_str().unwrap() {
                "new" => {
                    let (have, live, _) = conversation.says();
                    assert_eq!((have, live), (q("h"), q("l")), "{name}");
                    conversation.apply(feed::answer(&ran(step)).unwrap());
                }
                "old" => {
                    let (before, after) = conversation.hole().expect("a hole");
                    let (before, after) = (before.to_owned(), after.map(str::to_owned));
                    assert_eq!(Some(&before), q("before").as_ref(), "{name}");
                    assert_eq!(after, q("after"), "{name}");
                    let old = feed::answer(&ran(step)).unwrap();
                    assert!(conversation.fill(&before, after.as_deref(), old), "{name}");
                }
                _ => continue,
            }
            assert_eq!(shows(&conversation), step["shows"], "{name}");
            let saved = serde_json::to_string(&conversation).unwrap();
            let read: Conversation = serde_json::from_str(&saved).unwrap();
            assert_eq!(read.entries(), conversation.entries(), "{name}: saved");
            assert_eq!(read.have(), conversation.have(), "{name}: saved");
            assert!(read.live().is_none() && read.status().is_none(), "{name}");
        }
    }
}

#[test]
fn an_example_with_what_was_there_before_it_shows_as_it_says() {
    let all = examples();
    let mut seen = 0;
    for step in all["other"].as_array().unwrap() {
        let Some(had) = step.get("had") else { continue };
        let name = step["name"].as_str().unwrap();
        let written = json!({"items": had["items"], "h": step["query"]["h"]});
        let mut conversation: Conversation = serde_json::from_value(written).unwrap();
        assert_eq!(
            conversation.says().0.as_deref(),
            step["query"]["h"].as_str()
        );
        conversation.apply(feed::answer(&ran(step)).unwrap());
        assert_eq!(shows(&conversation), step["shows"], "{name}");
        seen += 1;
    }
    assert!(seen >= 1);
}

#[test]
fn an_unknown_kind_is_kept_as_it_came() {
    let all = examples();
    let mut conversation = Conversation::default();
    conversation.apply(feed::answer(&packed(&all["unknown"]["answer"])).unwrap());
    let item = conversation.item("20000001").unwrap();
    assert!(item.known().is_none());
    assert_eq!(
        serde_json::to_value(item.as_ref()).unwrap(),
        json!({"d": "20000001", "k": "q", "x": "?", "zz": 1})
    );
}

#[test]
fn a_call_that_brought_no_answer_says_why() {
    let all = examples();
    for case in all["transport"].as_array().unwrap() {
        let result = match case["error"]["code"].as_str() {
            Some("spawn_failed") => Err(error(ErrorKind::SpawnFailed, "")),
            Some(_) => Err(error(ErrorKind::Unavailable, "")),
            None => Ok(serde_json::from_value(case["result"].clone()).unwrap()),
        };
        let failure = feed::answer::<feed::New>(&result).expect_err("no answer");
        let means = match failure {
            Failure::NoFeed => "no_feed",
            Failure::NoChat => "no_chat",
            Failure::Lost => "retry",
            Failure::Refused(_) => "refused",
        };
        assert_eq!(means, case["means"], "{}", case["name"]);
    }
    for step in all["errors"].as_array().unwrap() {
        let Err(Failure::Refused(refusal)) = feed::answer::<feed::New>(&ran(step)) else {
            panic!("{}", step["name"]);
        };
        assert_eq!(json!(refusal.name), step["answer"]["e"]);
    }
}

#[test]
fn an_answer_that_unpacks_to_too_much_is_lost() {
    let big = "a".repeat(33 * 1024 * 1024);
    let answer = packed(&json!({"i": [{"d": "1", "k": "a", "x": big}], "a": null, "h": "1"}));
    assert_eq!(
        feed::answer::<feed::New>(&answer).unwrap_err(),
        Failure::Lost
    );
}

fn text(conversation: &Conversation, id: &str) -> String {
    match conversation.item(id).and_then(|i| i.known()) {
        Some(Known::Pi { text, from: None }) => text.clone(),
        other => panic!("{other:?}"),
    }
}

fn apply(conversation: &mut Conversation, answer: Value) -> Applied {
    conversation.apply(feed::answer(&packed(&answer)).unwrap())
}

#[test]
fn live_text_that_doesnt_go_on_is_dropped_and_nothing_else_is() {
    let mut c = Conversation::default();
    apply(
        &mut c,
        json!({"a": null, "h": "1", "i": [{"d": "1.0", "k": "a", "x": "One"}]}),
    );
    apply(
        &mut c,
        json!({"l": {"m": "7", "p": [{"b": 0, "o": 0, "n": 3, "x": "🌊a"}]}}),
    );
    assert_eq!(c.says().1.as_deref(), Some("7.0.3"), "in UTF-16 units");

    let mut gap = c.clone();
    apply(
        &mut gap,
        json!({"l": {"m": "7", "p": [{"b": 0, "o": 5, "n": 6, "x": "z"}]}}),
    );
    assert!(gap.live().is_none());
    assert_eq!(gap.have(), Some("1"));

    let finished = json!({"a": "1.0", "h": "2", "l": null,
        "i": [{"d": "2.0", "k": "a", "x": "b", "from": 4}]});
    let mut short = c.clone();
    assert_eq!(apply(&mut short, finished), Applied::Shown);
    assert_eq!(short.have(), Some("1"), "asked for again with what it had");
    assert!(short.live().is_none());

    let finished = json!({"a": "1.0", "h": "2", "l": null,
        "i": [{"d": "2.0", "k": "a", "x": "b", "from": 3}]});
    assert_eq!(apply(&mut c, finished), Applied::Saved);
    assert_eq!(text(&c, "2.0"), "🌊ab");

    let another = json!({"l": {"m": "8", "p": [{"b": 1, "o": 0, "n": 2, "x": "hi"}]}});
    apply(&mut c, another);
    assert_eq!(c.says().1.as_deref(), Some("8.1.2"));
}

#[test]
fn items_after_one_it_never_had_stand_alone_behind_a_hole() {
    let mut c = Conversation::default();
    apply(
        &mut c,
        json!({"a": null, "h": "1", "i": [{"d": "1.0", "k": "a", "x": "One"}]}),
    );
    apply(
        &mut c,
        json!({"a": "nowhere", "h": "9", "i": [{"d": "9.0", "k": "a", "x": "Nine"}]}),
    );
    assert_eq!(c.entries().len(), 2);
    assert_eq!(c.entries()[0], Entry::Hole);
    assert_eq!(c.hole(), Some(("9.0", None)));
}

/// A phone with one Pi session in front, whose feed answers when it's told to.
struct Rig {
    m: Model,
    core: Core,
    told: Vec<Told>,
    rest: Vec<Effect>,
}

fn key() -> Key {
    Key {
        core: "core-1".into(),
        session: SESSION.into(),
    }
}

impl Rig {
    fn new(on: bool) -> Rig {
        let mut core = Core::new(
            doc(vec![space(
                "sp1",
                vec![
                    tab("tb1", vec![pane("p1", "t1")]),
                    tab("tb2", vec![pane("p2", "t2")]),
                ],
            )]),
            vec![shell("t1", "/home/me/one"), shell("t2", "/home/me/two")],
        );
        core.exec_held = true;
        core.label_elsewhere("t1", chat::LABEL, LABEL);
        let mut m = connected(&mut core);
        m.step(0.0, Event::Chat(chat::Event::On(on)));
        let mut rig = Rig {
            m,
            core,
            told: Vec::new(),
            rest: Vec::new(),
        };
        rig.step(Event::Core(CoreInfo {
            id: "core-1".into(),
            ..Default::default()
        }));
        rig
    }

    fn opened() -> Rig {
        let mut rig = Rig::new(true);
        assert_eq!(rig.told(), [Told::Open(key())]);
        rig.hear(chat::Event::Saved(key(), None));
        rig
    }

    fn step(&mut self, input: impl Into<model::Input>) {
        for effect in drive(&mut self.m, &mut self.core, input) {
            match effect {
                Effect::Chat(told) => self.told.push(told),
                other => self.rest.push(other),
            }
        }
    }

    fn hear(&mut self, event: chat::Event) {
        self.step(Event::Chat(event));
    }

    fn told(&mut self) -> Vec<Told> {
        std::mem::take(&mut self.told)
    }

    fn at(&mut self, now: f64) {
        self.core.now = now;
        self.step(Event::Tick);
    }

    /// The calls that haven't been answered, by address.
    fn asked(&self) -> Vec<String> {
        let curl = |exec: &MachineExec| exec.argv[0] == "curl";
        self.core
            .held
            .iter()
            .filter(|(_, exec)| curl(exec))
            .map(|(_, exec)| exec.argv[6]["http://pi/v1/".len()..].to_owned())
            .collect()
    }

    fn take(&mut self, call: &str) -> Token {
        let at = self
            .core
            .held
            .iter()
            .position(|(_, exec)| exec.argv.last().is_some_and(|u| u.contains(call)))
            .unwrap_or_else(|| panic!("no {call} in {:?}", self.asked()));
        self.core.held.remove(at).0
    }

    fn answer(&mut self, call: &str, result: Result<ExecResult, RpcError>) {
        let token = self.take(call);
        self.step(Event::Executed { token, result });
    }

    fn says(&mut self, call: &str, answer: Value) {
        self.answer(call, packed(&answer));
    }

    fn chat(&self) -> &chat::Chat {
        self.m.chat(&key()).expect("the chat")
    }
}

#[test]
fn off_it_is_only_the_terminal_and_on_a_session_opens_with_its_newest() {
    let rig = Rig::new(false);
    assert!(rig.asked().is_empty() && rig.told.is_empty());
    assert_eq!(rig.m.chat_offered("t1"), None);
    assert_eq!(rig.m.terminals_on_screen(), ["t1"]);

    let mut rig = Rig::opened();
    assert_eq!(rig.m.chat_shown("t1"), Some(key()));
    assert_eq!(rig.m.chat_shown("t2"), None, "no feed there");
    assert!(rig.m.terminals_on_screen().is_empty());
    assert_eq!(rig.asked(), ["new?n=5"]);
    let first = named(
        "conversation",
        "Opening with nothing saved: the newest three",
    );
    rig.answer("new", ran(&first));
    assert_eq!(rig.told(), [Told::Save(key())]);
    assert_eq!(
        rig.asked(),
        ["new?h=1000000f&t=44136f&wait=25", "old?before=1000000b.0"],
        "one waits for news while the older ones come"
    );
    let old = named(
        "conversation",
        "Older messages: three before the oldest one shown",
    );
    rig.answer("old", ran(&old));
    let rest = named(
        "conversation",
        "Older messages: the rest, back to the start",
    );
    rig.answer("old", ran(&rest));
    assert_eq!(rig.asked(), ["new?h=1000000f&t=44136f&wait=25"]);
    assert_eq!(rig.chat().conversation().entries().len(), 9);
}

#[test]
fn what_was_saved_shows_at_once_and_only_what_is_missing_is_asked_for() {
    let mut rig = Rig::new(true);
    assert!(
        rig.asked().is_empty(),
        "nothing before the saved copy is in"
    );
    let saved = json!({"items": [{"d": "1.0", "k": "a", "x": "One"}], "h": "1"});
    let saved = serde_json::from_value(saved).unwrap();
    rig.hear(chat::Event::Saved(key(), Some(saved)));
    assert_eq!(rig.chat().conversation().entries().len(), 1);
    assert_eq!(rig.asked(), ["new?h=1&wait=25"]);

    rig.step(Event::Lost);
    assert_eq!(rig.chat().conversation().entries().len(), 1);
    assert_eq!(rig.m.chat_shown("t1"), Some(key()), "still there offline");
}

#[test]
fn an_empty_conversation_waits_from_zero() {
    let mut rig = Rig::opened();
    rig.says("new", json!({"a": null, "i": [], "h": "0"}));
    assert_eq!(rig.asked(), ["new?h=0&wait=25"]);
}

#[test]
fn a_lost_answer_is_asked_for_again_ever_less_often_and_at_once_when_connected() {
    let mut rig = Rig::opened();
    let lost = || Err::<ExecResult, _>(error(ErrorKind::Unavailable, "16 are running"));
    let mut now = 0.0;
    for wait in [1.0, 2.0, 4.0, 8.0, 16.0, 30.0, 30.0] {
        rig.answer("new", lost());
        assert!(rig.asked().is_empty());
        assert!(rig.rest.contains(&Effect::WakeAt(now + wait)), "{wait}");
        rig.at(now + wait - 0.1);
        assert!(rig.asked().is_empty(), "{wait}: not yet");
        now += wait;
        rig.at(now);
        assert_eq!(rig.asked(), ["new?n=5"], "{wait}");
    }
    rig.answer("new", lost());
    rig.step(Event::Lost);
    assert!(rig.asked().is_empty());
    rig.step(Event::Connected);
    let snapshot = rig.core.snapshot();
    rig.step(snapshot);
    assert_eq!(rig.asked(), ["new?n=5"]);
}

#[test]
fn an_answer_from_before_the_connection_dropped_is_ignored() {
    let mut rig = Rig::opened();
    let token = rig.take("new");
    rig.step(Event::Lost);
    rig.step(Event::Connected);
    let snapshot = rig.core.snapshot();
    rig.step(snapshot);
    rig.step(Event::Executed {
        token,
        result: packed(&json!({"a": null, "i": [], "h": "0"})),
    });
    assert!(!rig.chat().conversation().started());
    assert_eq!(rig.asked(), ["new?n=5"]);
}

#[test]
fn no_feed_keeps_what_shows_and_a_changed_label_asks_at_once() {
    let mut rig = Rig::opened();
    rig.says(
        "new",
        json!({"a": null, "h": "1", "i": [{"d": "1.0", "k": "a", "x": "One"}],
            "t": {"v": "a", "now": 5000, "w": 1000}}),
    );
    assert!(rig.chat().worked(u64::MAX / 2000).is_some());
    rig.answer("new", exited(7));
    assert!(
        rig.chat().status().is_none(),
        "whether it works isn't known"
    );
    assert_eq!(rig.chat().conversation().entries().len(), 1);
    assert!(rig.asked().is_empty());

    let reloaded = LABEL.replace("4f1c9a02", "00000001");
    let event = rig.core.label_elsewhere("t1", chat::LABEL, &reloaded);
    rig.step(event);
    assert_eq!(rig.asked(), ["new?h=1&wait=25"]);
    let (_, exec) = rig.core.held.last().unwrap();
    assert!(exec.argv[5].ends_with("00000001.sock"));

    let other = reloaded.replace(SESSION, "another-session");
    let event = rig.core.label_elsewhere("t1", chat::LABEL, &other);
    rig.step(event);
    let other = Key {
        session: "another-session".into(),
        ..key()
    };
    assert_eq!(rig.m.chat_shown("t1"), Some(other.clone()));
    assert!(rig.told().contains(&Told::Open(other)));
}

#[test]
fn a_machine_without_curl_has_no_chat_until_it_connects_again() {
    let mut rig = Rig::opened();
    rig.answer("new", Err(error(ErrorKind::SpawnFailed, "no curl")));
    assert_eq!(rig.m.chat_offered("t1"), None);
    assert_eq!(rig.m.terminals_on_screen(), ["t1"]);
    rig.step(Event::Connected);
    assert!(rig.m.chat_offered("t1").is_some());
}

#[test]
fn only_the_chat_on_screen_asks_and_switching_to_the_terminal_is_remembered() {
    let mut rig = Rig::opened();
    rig.says("new", json!({"a": null, "i": [], "h": "0"}));
    rig.step(model::Action::FocusPane("p2".into()));
    rig.core.now = 25.0;
    rig.says("new", json!({}));
    assert!(rig.asked().is_empty(), "another tab shows");
    rig.step(model::Action::FocusPane("p1".into()));
    assert_eq!(rig.asked().len(), 1);

    rig.says("new", json!({"a": null, "h": "1", "i": []}));
    rig.hear(chat::Event::Show {
        terminal: "t1".into(),
        chat: false,
    });
    assert_eq!(rig.m.chat_shown("t1"), None);
    assert!(rig.m.chat_offered("t1").is_some());
    assert_eq!(rig.m.terminals_on_screen(), ["t1"]);
    let view = model::View::from_json(&rig.m.saved_view().to_json()).unwrap();
    assert_eq!(view.as_terminal.len(), 1);
    rig.core.now = 50.0;
    rig.says("new", json!({}));
    assert!(rig.asked().is_empty());

    rig.hear(chat::Event::Show {
        terminal: "t1".into(),
        chat: true,
    });
    assert_eq!(rig.asked(), ["new?h=1&wait=25"]);
    rig.step(Event::WindowActive(false));
    rig.core.now = 75.0;
    rig.says("new", json!({}));
    assert!(rig.asked().is_empty(), "Horde isn't in front");
}

#[test]
fn a_group_opens_grows_from_its_last_row_and_asks_for_more_when_told() {
    let mut rig = Rig::opened();
    rig.says(
        "new",
        json!({"a": null, "h": "1", "i": [{"d": "g", "k": "g", "c": 2}]}),
    );
    let toggle = |rig: &mut Rig| rig.hear(chat::Event::Group(key(), "g".into()));
    let rows = |rig: &Rig| -> Vec<String> {
        let group = rig.chat().group("g").expect("open");
        group.rows.iter().map(|r| r.id.clone()).collect()
    };
    toggle(&mut rig);
    assert!(rig.chat().group("g").unwrap().loading());
    rig.says(
        "open",
        json!({"r": [{"d": "1", "k": "t", "t": "bash", "x": "a"}, {"d": "2", "k": "t", "run": 1}]}),
    );
    assert_eq!(rows(&rig), ["1", "2"]);
    assert_eq!(rig.asked(), ["new?h=1&wait=25"]);

    let grown = json!({"a": null, "h": "2", "i": [{"d": "g", "k": "g", "c": 3}]});
    rig.says("new", grown.clone());
    rig.answer("open?d=g&from=2", Err(error(ErrorKind::Unavailable, "")));
    rig.at(1.0);
    rig.says(
        "open?d=g&from=2",
        json!({"r": [{"d": "2", "k": "t"}, {"d": "3", "k": "h"}], "more": 1}),
    );
    assert_eq!(rows(&rig), ["1", "2", "3"]);

    rig.says("new", grown.clone());
    assert_eq!(rig.asked().len(), 1, "there was more anyway");
    rig.hear(chat::Event::More(key(), "g".into()));
    rig.says("open?d=g&from=3", json!({"r": [{"d": "3", "k": "h"}]}));
    assert!(!rig.chat().group("g").unwrap().more);

    toggle(&mut rig);
    assert!(rig.chat().group("g").is_none());
    rig.says("new", grown);
    assert_eq!(rig.asked().len(), 1, "closed, it asks for nothing");
    toggle(&mut rig);
    rig.answer("open?d=g&from=3", refused("gone"));
    assert!(!rig.chat().group("g").unwrap().gone, "only that row may be");
    rig.answer("open?d=g", refused("gone"));
    assert!(rig.chat().group("g").unwrap().gone);
    assert_eq!(rig.asked().len(), 1);
    toggle(&mut rig);
    toggle(&mut rig);
    rig.says("open?d=g", json!({"r": [{"d": "1", "k": "t"}]}));
    assert!(!rig.chat().group("g").unwrap().gone, "opened again");
}

#[test]
fn all_of_a_command_that_ran_is_asked_for_again_once_it_has_finished() {
    let mut rig = Rig::opened();
    let group = |h: &str| json!({"a": null, "h": h, "i": [{"d": "g", "k": "g", "c": 1}]});
    rig.says("new", group("1"));
    rig.hear(chat::Event::Group(key(), "g".into()));
    let running = json!({"d": "1", "k": "t", "x": "ls", "xa": 900, "run": 1});
    rig.says("open?d=g", json!({"r": [running]}));
    rig.hear(chat::Event::Full(key(), "1".into()));
    rig.says("full?d=1", json!({"x": "ls and more"}));
    rig.says("new", group("2"));
    let done = json!({"d": "1", "k": "t", "x": "ls", "xa": 900, "o": "a", "oa": 9000});
    rig.says("open?d=g&from=1", json!({"r": [done]}));
    assert_eq!(rig.chat().whole("1").unwrap().full, None);
    rig.says("full?d=1", json!({"x": "ls and more", "o": "all"}));
    let full = rig.chat().whole("1").unwrap().full.clone().unwrap();
    assert_eq!(full.output.as_deref(), Some("all"));
}

#[test]
fn a_group_that_comes_again_with_less_in_it_is_opened_afresh() {
    let mut rig = Rig::opened();
    let group = |h: &str, c: u32| json!({"a": null, "h": h, "i": [{"d": "g", "k": "g", "c": c}]});
    rig.says("new", group("1", 2));
    rig.hear(chat::Event::Group(key(), "g".into()));
    let row = |id: &str| json!({"d": id, "k": "t", "t": "bash", "x": "ls"});
    rig.says("open?d=g", json!({"r": [row("1"), row("2")], "more": 1}));
    rig.says("new", group("2", 1));
    assert_eq!(
        rig.chat().group("g").unwrap().rows.len(),
        2,
        "until it comes"
    );
    rig.says("open?d=g", json!({"r": [row("1")]}));
    assert_eq!(rig.chat().group("g").unwrap().rows.len(), 1);
}

#[test]
fn a_cut_connection_asks_for_an_open_groups_rows_again() {
    let mut rig = Rig::opened();
    rig.says(
        "new",
        json!({"a": null, "h": "1", "i": [{"d": "g", "k": "g", "c": 2}]}),
    );
    rig.hear(chat::Event::Group(key(), "g".into()));
    rig.step(Event::Lost);
    rig.core.held.clear();
    rig.step(Event::Connected);
    let snapshot = rig.core.snapshot();
    rig.step(snapshot);
    assert_eq!(rig.asked(), ["new?h=1&wait=25", "open?d=g"]);
}

#[test]
fn small_pictures_come_two_at_a_time_and_one_that_cant_be_made_isnt_asked_for_again() {
    let mut rig = Rig::opened();
    rig.says("new", json!({"a": null, "i": [], "h": "0"}));
    let copy = |id: &str| Copy {
        id: id.into(),
        size: (498, 312),
    };
    let wanted = ["a", "b", "c"].map(copy).to_vec();
    rig.hear(chat::Event::Pictures(key(), wanted));
    assert_eq!(
        rig.asked()[1..],
        ["pic?d=a&w=498&h=312", "pic?d=b&w=498&h=312"]
    );
    rig.told();
    rig.answer("pic?d=a", printed("JPEG"));
    assert_eq!(
        rig.told(),
        [Told::Picture(key(), copy("a"), b"JPEG".as_slice().into())]
    );
    rig.answer("pic?d=b", refused("nopic"));
    rig.answer("pic?d=c", printed("JPEG"));
    assert_eq!(rig.asked().len(), 1);
    rig.at(100.0);
    assert!(!rig.asked().iter().any(|a| a.contains("pic?")));
    let event = rig
        .core
        .label_elsewhere("t1", chat::LABEL, &LABEL.replace("4f1c", "aaaa"));
    rig.step(event);
    assert!(rig.asked().iter().any(|a| a.contains("pic?d=b")));
}

#[test]
fn the_original_opens_in_the_picture_popup_and_a_failure_says_so() {
    let mut rig = Rig::opened();
    rig.hear(chat::Event::File(key(), "a".into()));
    rig.says("file?d=a", json!({"list": "/tmp/list.json"}));
    assert_eq!(rig.m.pictures().unwrap().shown(), "/tmp/list.json");

    rig.hear(chat::Event::File(key(), "b".into()));
    rig.rest.clear();
    rig.answer("file?d=b", refused("gone"));
    let toast = |rig: &Rig| {
        rig.rest.iter().find_map(|e| match e {
            Effect::Toast(toast) => Some(toast.body.clone()),
            _ => None,
        })
    };
    assert_eq!(toast(&rig).as_deref(), Some("It can't be opened any more"));
    rig.rest.clear();
    rig.step(Event::Lost);
    rig.hear(chat::Event::File(key(), "b".into()));
    assert_eq!(toast(&rig).as_deref(), Some("Its machine isn't connected"));
}

#[test]
fn a_picture_that_comes_after_he_moved_on_stays_shut() {
    let mut rig = Rig::opened();
    rig.hear(chat::Event::File(key(), "a".into()));
    rig.hear(chat::Event::File(key(), "b".into()));
    rig.says("file?d=a", json!({"list": "/tmp/a.json"}));
    assert!(rig.m.pictures().is_none(), "he opened another since");
    rig.step(model::Action::FocusPane("p2".into()));
    rig.says("file?d=b", json!({"list": "/tmp/b.json"}));
    assert!(rig.m.pictures().is_none(), "another session shows");

    rig.step(model::Action::FocusPane("p1".into()));
    rig.hear(chat::Event::File(key(), "c".into()));
    rig.step(model::Action::FocusPane("p2".into()));
    rig.step(model::Action::FocusPane("p1".into()));
    rig.hear(chat::Event::File(key(), "c".into()));
    rig.says("file?d=c", json!({"list": "/tmp/c.json"}));
    assert_eq!(rig.m.pictures().unwrap().shown(), "/tmp/c.json");
}

#[test]
fn what_makes_no_sense_to_the_feed_isnt_repeated_and_older_ones_wait_for_news() {
    let mut rig = Rig::opened();
    rig.says(
        "new",
        json!({"a": null, "more": 1, "h": "1", "i": [{"d": "1.0", "k": "a", "x": "One"}]}),
    );
    rig.answer("old", refused("gone"));
    assert_eq!(rig.asked(), ["new?h=1&wait=25"]);
    rig.core.now = 25.0;
    rig.says("new", json!({}));
    assert_eq!(rig.asked().len(), 2, "the older ones are asked for again");
    rig.answer("new", refused("bad"));
    rig.at(500.0);
    assert!(!rig.asked().iter().any(|a| a.starts_with("new")));
}

#[test]
fn empty_answers_that_dont_wait_arent_asked_for_in_a_loop() {
    let mut rig = Rig::opened();
    rig.says("new", json!({"a": null, "i": [], "h": "0"}));
    rig.says("new", json!({}));
    assert!(rig.asked().is_empty());
    rig.at(1.0);
    assert_eq!(rig.asked().len(), 1);
}

#[test]
fn another_cores_model_goes_on_with_what_was_read() {
    let mut rig = Rig::opened();
    rig.says(
        "new",
        json!({"a": null, "h": "1", "i": [{"d": "1.0", "k": "a", "x": "One"}]}),
    );
    let mut there = Rig::new(true);
    there.m.take_chats(&mut rig.m);
    there.step(Event::Tick);
    assert_eq!(there.chat().conversation().entries().len(), 1);
    assert_eq!(there.asked(), ["new?h=1&wait=25"]);
}

#[test]
fn a_dialog_only_the_terminal_shows_is_known_from_the_blocked_status() {
    let mut rig = Rig::opened();
    assert_eq!(rig.m.chat_blocked("t1"), None);
    rig.core.terminals.get_mut("t1").unwrap().status = Some(herdr_proto::Status {
        msg: "Dangerous command".into(),
        ..Default::default()
    });
    let event = rig.core.report("t1", herdr_proto::StatusState::Blocked, 1);
    rig.step(event);
    assert_eq!(rig.m.chat_blocked("t1"), Some("Dangerous command"));
}
