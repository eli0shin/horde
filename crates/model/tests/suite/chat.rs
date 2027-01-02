use crate::support;

use herdr_proto::methods::{ExecResult, MachineExec};
use herdr_proto::types::CoreInfo;
use herdr_proto::{ErrorKind, RpcError, StatusState};
use model::chat::{
    self, Applied, Attached, Call, Conversation, Copy, Entry, Failure, Feed, Key, Known, Told, feed,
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
        "send" => Call::Send {
            session: step["body"]["s"].as_str()?.to_owned(),
            id: step["body"]["n"].as_str()?.to_owned(),
            text: step["body"]["x"].as_str()?.to_owned(),
        },
        "stop" => Call::Stop(step["body"]["w"].as_f64()?),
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
    let input = |text: &str| {
        use base64::Engine;
        let json = base64::engine::general_purpose::STANDARD.decode(text);
        serde_json::from_slice::<Value>(&json.unwrap()).unwrap()
    };
    for part in ["conversation", "away", "details", "other", "stop", "errors"] {
        for step in all[part].as_array().unwrap() {
            let Some(call) = call_of(step) else { continue };
            let exec = call.exec(&feed, Some("devbox"));
            assert_eq!(json!(exec.argv), step["argv"], "{}", step["name"]);
            assert_eq!(exec.on.as_deref(), Some("devbox"));
            let sent = exec.input.as_deref().map(input);
            assert_eq!(sent, step["input"].as_str().map(input), "{}", step["name"]);
            if let Some(timeout) = step["timeout"].as_f64() {
                assert_eq!(exec.timeout, Some(timeout), "{}", step["name"]);
            }
            seen += 1;
        }
    }
    assert!(seen >= 28, "{seen}");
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
    /// Showing its terminal, as no session here has been a chat.
    fn new() -> Rig {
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
        let m = connected(&mut core);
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

    /// On its chat.
    fn chatting() -> Rig {
        let mut rig = Rig::new();
        rig.show("t1", true);
        rig
    }

    fn opened() -> Rig {
        let mut rig = Rig::chatting();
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

    fn show(&mut self, terminal: &str, chat: bool) {
        let terminal = terminal.into();
        self.hear(chat::Event::Show { terminal, chat });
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
            .map(|(_, exec)| exec.argv.last().unwrap()["http://pi/v1/".len()..].to_owned())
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
fn a_session_is_its_terminal_until_its_switched_and_then_opens_with_its_newest() {
    let mut rig = Rig::new();
    finishes(&mut rig, "t1", 1);
    rig.at(600.0);
    assert!(rig.asked().is_empty() && rig.told.is_empty());
    assert_eq!(rig.m.chat_offered("t1"), Some(key()));
    assert_eq!(rig.m.chat_shown("t1"), None);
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
    let conversation = rig.chat().conversation().clone();
    assert_eq!(rig.told(), [Told::Save(key(), conversation)]);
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
    let mut rig = Rig::chatting();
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

    rig.told();
    let other = reloaded.replace(SESSION, "another-session");
    let event = rig.core.label_elsewhere("t1", chat::LABEL, &other);
    rig.step(event);
    let other = Key {
        session: "another-session".into(),
        ..key()
    };
    assert_eq!(rig.m.chat_offered("t1"), Some(other.clone()));
    assert_eq!(rig.m.chat_shown("t1"), None, "a new session is a terminal");
    assert!(rig.told().is_empty() && rig.asked().len() == 1);
    rig.show("t1", true);
    assert_eq!(rig.told(), [Told::Open(other)]);
    let event = rig.core.label_elsewhere("t2", chat::LABEL, LABEL);
    rig.step(event);
    assert_eq!(rig.m.chat_shown("t2"), Some(key()), "wherever it's resumed");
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
    rig.show("t1", false);
    assert_eq!(rig.m.chat_shown("t1"), None);
    assert!(rig.m.chat_offered("t1").is_some());
    assert_eq!(rig.m.terminals_on_screen(), ["t1"]);
    let view = model::View::from_json(&rig.m.saved_view().to_json()).unwrap();
    assert!(view.as_chat.is_empty() && view.chat.is_none());
    rig.core.now = 50.0;
    rig.says("new", json!({}));
    assert!(rig.asked().is_empty());

    rig.show("t1", true);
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
    let mut there = Rig::chatting();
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

fn back(rig: &mut Rig) {
    rig.step(Event::Connected);
    let snapshot = rig.core.snapshot();
    rig.step(snapshot);
}

fn write(rig: &mut Rig, text: &str) {
    rig.hear(chat::Event::Draft(key(), text.into()));
    rig.hear(chat::Event::Send(key()));
}

fn outgoing(rig: &Rig) -> Vec<(String, chat::How)> {
    let all = rig.chat().outgoing().iter();
    all.map(|m| (m.text.clone(), m.how.clone())).collect()
}

/// The messages that are out and have no answer, in full.
fn sending(rig: &Rig) -> Vec<Value> {
    use base64::Engine;
    let held = rig.core.held.iter();
    let sends = held.filter(|(_, e)| e.argv.last().is_some_and(|u| u.ends_with("/send")));
    sends
        .map(|(_, e)| {
            let json = base64::engine::general_purpose::STANDARD.decode(e.input.as_ref().unwrap());
            serde_json::from_slice(&json.unwrap()).unwrap()
        })
        .collect()
}

fn toasts(rig: &mut Rig) -> Vec<(String, String)> {
    let toasts = std::mem::take(&mut rig.rest).into_iter();
    let toasts = toasts.filter_map(|effect| match effect {
        Effect::Toast(toast) => Some((toast.title, toast.body)),
        _ => None,
    });
    toasts.collect()
}

/// A session that's open and read.
fn reading() -> Rig {
    let mut rig = Rig::opened();
    rig.says(
        "new",
        json!({"a": null, "h": "1", "i": [{"d": "1.0", "k": "a", "x": "One"}], "t": {"v": "1", "now": 0}}),
    );
    rig.told();
    rig
}

#[test]
fn a_message_is_saved_before_it_goes_and_shows_until_its_in_the_conversation() {
    let mut rig = reading();
    rig.hear(chat::Event::Draft(key(), "Fix it".into()));
    assert_eq!(rig.told(), [Told::Written { now: false }]);
    assert_eq!(rig.m.draft(&key()).text, "Fix it");

    let step = rig.m.step(0.0, Event::Chat(chat::Event::Send(key())));
    let at = |what: &dyn Fn(&Effect) -> bool| step.iter().position(what).unwrap();
    let saved = at(&|e| *e == Effect::Chat(Told::Written { now: true }));
    let went = at(&|e| matches!(e, Effect::Call { .. }));
    assert!(saved < went, "{step:?}");

    let mut rig = reading();
    write(&mut rig, "Fix it");
    assert!(rig.told().contains(&Told::Box(key())));
    assert_eq!(rig.m.draft(&key()).text, "");
    let sent = sending(&rig);
    assert_eq!(
        (&sent[0]["s"], &sent[0]["x"]),
        (&json!(SESSION), &json!("Fix it"))
    );
    let n = sent[0]["n"].as_str().unwrap().to_owned();
    assert!((16..=40).contains(&n.len()), "{n}");
    assert_eq!(outgoing(&rig), [("Fix it".into(), chat::How::Sending(0.0))]);

    rig.says("send", json!({"st": "held"}));
    assert_eq!(outgoing(&rig), [("Fix it".into(), chat::How::Held)]);
    rig.says(
        "new",
        json!({"t": {"v": "2", "now": 0, "w": 5, "q": [{"n": n, "x": "Fix it"}]}}),
    );
    assert_eq!(
        outgoing(&rig),
        [("Fix it".into(), chat::How::Queued)],
        "once"
    );
    rig.says(
        "new",
        json!({"a": "1.0", "h": "2", "i": [{"d": "2", "k": "u", "x": "Fix it", "n": n}],
            "t": {"v": "3", "now": 0, "w": 5}}),
    );
    assert!(outgoing(&rig).is_empty());
    assert!(rig.m.written().is_empty());
}

#[test]
fn a_lost_answer_sends_the_same_message_again_with_the_same_id() {
    let mut rig = reading();
    write(&mut rig, "Fix it");
    let first = sending(&rig);
    rig.answer("send", Err(error(ErrorKind::Unavailable, "")));
    assert!(sending(&rig).is_empty());
    assert_eq!(outgoing(&rig), [("Fix it".into(), chat::How::Waiting)]);
    rig.at(1.0);
    assert_eq!(sending(&rig), first);

    let old = rig.take("send");
    rig.step(Event::Lost);
    assert_eq!(outgoing(&rig), [("Fix it".into(), chat::How::Waiting)]);
    rig.step(Event::Executed {
        token: old,
        result: packed(&json!({"st": "held"})),
    });
    assert_eq!(
        outgoing(&rig),
        [("Fix it".into(), chat::How::Waiting)],
        "too late"
    );
    back(&mut rig);
    assert_eq!(sending(&rig), first, "at once, as the connection is back");
    rig.says("send", json!({"st": "in", "d": "7"}));
    assert!(outgoing(&rig).is_empty());
    rig.at(100.0);
    assert!(sending(&rig).is_empty());
}

#[test]
fn messages_written_offline_wait_in_order_and_go_one_at_a_time() {
    let mut rig = reading();
    rig.step(Event::Lost);
    write(&mut rig, "One");
    write(&mut rig, "Two");
    let waiting = |text: &str| (text.to_owned(), chat::How::Waiting);
    assert_eq!(outgoing(&rig), [waiting("One"), waiting("Two")]);
    assert!(sending(&rig).is_empty());

    let saved = serde_json::to_string(&rig.m.written()).unwrap();
    let mut rig = Rig::chatting();
    rig.hear(chat::Event::Written(serde_json::from_str(&saved).unwrap()));
    let texts = |rig: &Rig| {
        let all = sending(rig).into_iter();
        all.map(|m| m["x"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(texts(&rig), ["One"], "the next launch sends it");
    rig.says("send", json!({"st": "held"}));
    assert_eq!(texts(&rig), ["Two"]);
}

#[test]
fn a_message_goes_to_a_session_that_isnt_on_screen() {
    let mut rig = reading();
    rig.step(Event::Lost);
    write(&mut rig, "One");
    rig.step(model::Action::ShowTab("tb2".into()));
    back(&mut rig);
    assert_eq!(rig.m.terminals_on_screen(), ["t2"]);
    assert_eq!(sending(&rig).len(), 1);
}

#[test]
fn the_models_own_answers_come_from_the_examples() {
    let mut rig = reading();
    write(&mut rig, "Fix it");
    let step = named("errors", "A message that is too long");
    rig.answer("send", ran(&step));
    assert_eq!(rig.m.draft(&key()).text, "Fix it", "back in the box");
    assert!(outgoing(&rig).is_empty());
    assert_eq!(toasts(&mut rig)[0].0, "Your message wasn't sent");

    rig.hear(chat::Event::Send(key()));
    let step = named("errors", "A message for another session");
    rig.answer("send", ran(&step));
    assert_eq!(
        outgoing(&rig),
        [("Fix it".into(), chat::How::Waiting)],
        "kept"
    );
    assert!(toasts(&mut rig).is_empty());
}

#[test]
fn a_text_thats_too_long_stays_in_the_box() {
    let mut rig = reading();
    let long = "a".repeat(chat::outbox::MOST + 1);
    write(&mut rig, &long);
    assert!(sending(&rig).is_empty());
    assert_eq!(rig.m.draft(&key()).text.len(), long.len());
    assert_eq!(toasts(&mut rig).len(), 1);
    write(&mut rig, &long[1..]);
    assert_eq!(sending(&rig).len(), 1);
    write(&mut rig, " \n");
    assert_eq!(rig.chat().outgoing().len(), 1, "nor is a blank one sent");
}

#[test]
fn a_held_message_that_went_in_on_another_branch_goes_once_pi_says_so_after_it() {
    let mut rig = reading();
    write(&mut rig, "Fix it");
    rig.says("send", json!({"st": "held"}));
    let idle = json!({"t": {"v": "2", "now": 0}});
    rig.says("new", idle);
    assert_eq!(outgoing(&rig).len(), 1, "asked before it was held");
    rig.says("new", json!({"t": {"v": "3", "now": 0, "w": 9}}));
    assert_eq!(outgoing(&rig).len(), 1, "Pi works");
    rig.at(30.0);
    rig.says("new", json!({"t": {"v": "4", "now": 0}}));
    assert!(outgoing(&rig).is_empty());
}

#[test]
fn what_another_device_sent_shows_while_pi_has_it_waiting() {
    let mut rig = reading();
    rig.says(
        "new",
        json!({"t": {"v": "2", "now": 0, "w": 5, "q": [{"n": "01JGHX4T9QK3V7M2C8B5N6P0RS", "x": "Hi"}]}}),
    );
    assert_eq!(outgoing(&rig), [("Hi".into(), chat::How::Queued)]);
    assert!(rig.m.written().is_empty());
}

fn upload(rig: &mut Rig) -> (Token, Attached, String) {
    let told = rig.told().into_iter();
    let mut uploads = told.filter_map(|told| match told {
        Told::Upload {
            token,
            file,
            address,
            ..
        } => Some((token, file, address)),
        _ => None,
    });
    uploads.next().expect("an upload")
}

#[test]
fn files_land_one_by_one_before_the_message_that_names_them() {
    let mut rig = reading();
    let files = ["shot 1.png", "stations.csv"].map(Attached::new);
    rig.hear(chat::Event::Attach(key(), files.to_vec()));
    write(&mut rig, "Like this");
    let (token, file, address) = upload(&mut rig);
    assert_eq!((&file, &*address), (&files[0], "t1"));
    assert!(sending(&rig).is_empty());
    rig.hear(chat::Event::Uploaded(
        key(),
        token,
        Err(chat::Unlanded::Lost),
    ));
    rig.at(1.0);
    let (again, file, _) = upload(&mut rig);
    assert_eq!(file, files[0]);
    rig.hear(chat::Event::Uploaded(key(), token, Ok("/late".into())));
    rig.hear(chat::Event::Uploaded(
        key(),
        again,
        Ok("/f/shot 1.png".into()),
    ));
    let (token, file, _) = upload(&mut rig);
    assert_eq!(file, files[1]);

    // The first one is there, so a launch in between doesn't send it again.
    let saved = serde_json::to_string(&rig.m.written()).unwrap();
    let mut next = Rig::chatting();
    next.hear(chat::Event::Written(serde_json::from_str(&saved).unwrap()));
    assert_eq!(upload(&mut next).1, files[1]);

    rig.hear(chat::Event::Uploaded(
        key(),
        token,
        Ok("/f/stations.csv".into()),
    ));
    assert_eq!(
        sending(&rig)[0]["x"],
        "'/f/shot 1.png' /f/stations.csv Like this"
    );
    rig.told();
    rig.says("send", json!({"st": "in", "d": "7"}));
    let ids = files.map(|f| f.id).to_vec();
    assert!(
        rig.told().contains(&Told::Forget(ids)),
        "the phone's copies go"
    );
}

#[test]
fn a_file_that_cant_land_puts_the_message_back_in_the_box() {
    let mut rig = reading();
    let file = Attached::new("photos");
    rig.hear(chat::Event::Attach(key(), vec![file.clone()]));
    write(&mut rig, "Like this");
    rig.hear(chat::Event::Draft(key(), "And".into()));
    let (token, ..) = upload(&mut rig);
    let why = chat::Unlanded::Refused("It's a folder".into());
    rig.hear(chat::Event::Uploaded(key(), token, Err(why)));
    let draft = rig.m.draft(&key());
    assert_eq!(
        (&*draft.text, draft.files),
        ("Like this\n\nAnd", vec![file.clone()])
    );
    assert!(rig.told().contains(&Told::Box(key())));
    let said = ("Couldn't send photos".into(), "It's a folder".into());
    assert_eq!(toasts(&mut rig), [said]);
    rig.hear(chat::Event::Detach(key(), file.id.clone()));
    assert!(rig.told().contains(&Told::Forget(vec![file.id])));
}

#[test]
fn a_message_for_a_session_thats_no_longer_there_asks_where_it_goes() {
    let mut rig = reading();
    rig.step(Event::Lost);
    write(&mut rig, "For the old one");
    let other = "019b7c1e-0000-7000-8000-000000000000";
    let label = LABEL.replace(SESSION, other);
    rig.core.label_elsewhere("t1", chat::LABEL, &label);
    back(&mut rig);
    let new = Key {
        session: other.into(),
        ..key()
    };
    assert_eq!(rig.m.chat_shown("t1"), None, "it was never switched");
    let said = "A message waits for a closed session".to_owned();
    assert_eq!(toasts(&mut rig), [(said, "For the old one".to_owned())]);
    rig.show("t1", true);
    assert_eq!(rig.m.chat_shown("t1"), Some(new.clone()));
    assert!(sending(&rig).is_empty(), "it isn't sent there");
    let left = rig.m.chat(&new).unwrap().outgoing().to_vec();
    assert_eq!(left.len(), 1);
    let how = chat::How::Elsewhere {
        from: key(),
        closed: false,
        tried: false,
    };
    assert_eq!(left[0].how, how);

    let mut kept = rig.m.clone();
    let (id, to) = (left[0].id.clone(), new.clone());
    kept.step(
        0.0,
        Event::Chat(chat::Event::TakeBack { key: key(), id, to }),
    );
    assert_eq!(kept.draft(&new).text, "For the old one");

    let (id, to) = (left[0].id.clone(), new.clone());
    rig.hear(chat::Event::SendHere { key: key(), id, to });
    let sent = sending(&rig);
    assert_eq!(
        (&sent[0]["s"], &sent[0]["x"]),
        (&json!(other), &json!("For the old one"))
    );
    assert_ne!(sent[0]["n"], json!(left[0].id), "as a new message");
}

#[test]
fn a_message_whose_session_closed_says_so_once() {
    let mut rig = reading();
    rig.step(Event::Lost);
    write(&mut rig, "Too late");
    rig.core.terminals.remove("t1");
    back(&mut rig);
    rig.step(Event::Tick);
    let said = (
        "A message waits for a closed session".into(),
        "Too late".into(),
    );
    assert_eq!(toasts(&mut rig), [said]);
    let saved = serde_json::to_string(&rig.m.written()).unwrap();

    let mut rig = Rig::chatting();
    rig.step(Event::Lost);
    rig.core.terminals.remove("t1");
    let written = serde_json::from_str(&saved).unwrap();
    rig.hear(chat::Event::Written(written));
    back(&mut rig);
    assert!(toasts(&mut rig).is_empty(), "nor at the next launch");
    assert_eq!(rig.m.written().len(), 1, "it's kept");
}

/// Another session takes the terminal, as /new does.
fn another(rig: &mut Rig) -> Key {
    let other = "019b7c1e-0000-7000-8000-000000000000";
    let label = LABEL.replace(SESSION, other);
    rig.core.label_elsewhere("t1", chat::LABEL, &label);
    back(rig);
    rig.show("t1", true);
    Key {
        session: other.into(),
        ..key()
    }
}

fn first_how(rig: &Rig, key: &Key) -> chat::How {
    rig.m.chat(key).unwrap().outgoing()[0].how.clone()
}

#[test]
fn a_message_the_old_session_may_have_is_never_sent_as_another() {
    let mut rig = reading();
    write(&mut rig, "Fix it");
    rig.take("send");
    rig.step(Event::Lost);
    let new = another(&mut rig);
    let how = chat::How::Elsewhere {
        from: key(),
        closed: false,
        tried: true,
    };
    assert_eq!(first_how(&rig, &new), how);
    let id = rig.m.chat(&new).unwrap().outgoing()[0].id.clone();
    for event in [
        chat::Event::SendHere {
            key: key(),
            id: id.clone(),
            to: new.clone(),
        },
        chat::Event::TakeBack {
            key: key(),
            id: id.clone(),
            to: new.clone(),
        },
    ] {
        rig.hear(event);
    }
    assert!(sending(&rig).is_empty());
    assert_eq!(rig.m.draft(&new).text, "");
    rig.hear(chat::Event::Forget(key(), id));
    assert!(rig.m.written().is_empty());
}

#[test]
fn a_message_that_found_no_pi_can_still_go_elsewhere() {
    let tried = |answers: Vec<Result<ExecResult, _>>| {
        let mut rig = reading();
        write(&mut rig, "Fix it");
        for answer in answers {
            rig.answer("send", answer);
            rig.at(rig.core.now + 60.0);
        }
        rig.answer("send", exited(7));
        let new = another(&mut rig);
        match first_how(&rig, &new) {
            chat::How::Elsewhere { tried, .. } => tried,
            how => panic!("{how:?}"),
        }
    };
    let refused = ran(&named("errors", "A message for another session"));
    assert!(!tried(vec![]));
    assert!(!tried(vec![exited(7), refused]));
    let lost = Err(error(ErrorKind::Unavailable, ""));
    assert!(tried(vec![lost]), "the first may have come");
    assert!(tried(vec![exited(56)]), "Pi may have quit with it");
}

#[test]
fn a_message_that_went_out_keeps_its_paths_in_another_terminal() {
    let mut rig = reading();
    rig.hear(chat::Event::Attach(key(), vec![Attached::new("a.csv")]));
    write(&mut rig, "See");
    let (token, ..) = upload(&mut rig);
    rig.hear(chat::Event::Uploaded(key(), token, Ok("/f/a.csv".into())));
    let first = sending(&rig);
    assert_eq!(first[0]["x"], "/f/a.csv See");
    rig.take("send");
    rig.step(Event::Lost);
    let mut moved = rig.core.terminals.remove("t1").unwrap();
    moved.address = "t2".into();
    rig.core.terminals.insert("t2".into(), moved);
    rig.told();
    back(&mut rig);
    assert_eq!(sending(&rig), first);
    let told = rig.told();
    assert!(!told.iter().any(|t| matches!(t, Told::Upload { .. })));
}

#[test]
fn only_the_first_try_says_its_on_its_way() {
    for code in [7, 56] {
        let mut rig = reading();
        write(&mut rig, "Fix it");
        rig.answer("send", exited(code));
        rig.at(1.0);
        assert_eq!(sending(&rig).len(), 1);
        let waiting = ("Fix it".into(), chat::How::Waiting);
        assert_eq!(outgoing(&rig), [waiting], "{code}");
    }
}

#[test]
fn a_message_of_a_closed_session_shows_in_the_others() {
    let mut rig = reading();
    rig.step(Event::Lost);
    write(&mut rig, "Too late");
    let mut other = rig.core.terminals.remove("t1").unwrap();
    other.address = "t2".into();
    let label = LABEL.replace(SESSION, "019b7c1e-0000-7000-8000-000000000000");
    other.labels.insert(chat::LABEL.into(), label);
    rig.core.terminals.insert("t2".into(), other);
    rig.step(model::Action::ShowTab("tb2".into()));
    back(&mut rig);
    rig.show("t2", true);
    let new = rig.m.chat_shown("t2").expect("a chat");
    let how = chat::How::Elsewhere {
        from: key(),
        closed: true,
        tried: false,
    };
    assert_eq!(first_how(&rig, &new), how);
}

#[test]
fn stop_names_the_work_he_saw_and_is_never_repeated() {
    let mut rig = reading();
    rig.hear(chat::Event::Stop(key()));
    assert!(!rig.asked().contains(&"stop".into()), "Pi is idle");
    rig.says(
        "new",
        json!({"t": {"v": "2", "now": 0, "w": 1_798_867_201_000_u64}}),
    );
    rig.hear(chat::Event::Stop(key()));
    rig.hear(chat::Event::Stop(key()));
    assert!(rig.chat().stopping());
    let asked = rig.asked();
    assert_eq!(
        asked.iter().filter(|a| *a == "stop").count(),
        1,
        "{asked:?}"
    );
    rig.answer("stop", ran(&named("stop", "Stop")));
    assert!(!rig.chat().stopping());
    assert!(toasts(&mut rig).is_empty());

    for (result, why) in [
        (
            Err(error(ErrorKind::Unavailable, "")),
            "No answer from its machine",
        ),
        (exited(7), "Pi isn't running"),
    ] {
        rig.hear(chat::Event::Stop(key()));
        rig.answer("stop", result);
        assert_eq!(toasts(&mut rig), [("Couldn't stop Pi".into(), why.into())]);
        rig.at(rig.core.now + 60.0);
        assert!(!rig.asked().contains(&"stop".into()));
    }
}

#[test]
fn a_stop_with_no_connection_says_it_couldnt() {
    let mut rig = reading();
    rig.says("new", json!({"t": {"v": "2", "now": 0, "w": 5}}));
    rig.hear(chat::Event::Stop(key()));
    rig.step(Event::Lost);
    let dropped = ("Couldn't stop Pi".into(), "The connection dropped".into());
    assert_eq!(toasts(&mut rig), [dropped]);
    rig.hear(chat::Event::Stop(key()));
    let away = (
        "Couldn't stop Pi".into(),
        "Its machine isn't connected".into(),
    );
    assert_eq!(toasts(&mut rig), [away]);
}

fn session(name: &str) -> Key {
    Key {
        session: name.into(),
        ..key()
    }
}

/// On `t1`'s chat, with Pis in the terminals after it, each with a session by its name.
fn beside(others: &[&str]) -> Rig {
    let mut rig = Rig::opened();
    rig.says("new", json!({"a": null, "h": "1", "i": []}));
    for (i, name) in others.iter().enumerate() {
        let address = format!("t{}", i + 2);
        if !rig.core.terminals.contains_key(&address) {
            rig.core
                .terminals
                .insert(address.clone(), shell(&address, "/home/me/more"));
        }
        let label = format!("1 {name} /tmp/{name}.sock");
        let event = rig.core.label_elsewhere(&address, chat::LABEL, &label);
        rig.step(event);
        rig.show(&address, true);
    }
    assert!(rig.told().iter().all(|t| matches!(t, Told::Save(..))));
    rig
}

fn finishes(rig: &mut Rig, address: &str, turn: u64) {
    let event = rig.core.report(address, StatusState::Working, turn);
    rig.step(event);
    let t = rig.core.terminals.get_mut(address).unwrap();
    t.status_ms = Some(turn * 1000);
    let event = rig.core.report(address, StatusState::Idle, turn);
    rig.step(event);
}

fn read_before(have: &str) -> Option<Conversation> {
    let saved = json!({"items": [{"d": format!("{have}.0"), "k": "a", "x": "Old"}], "h": have});
    Some(serde_json::from_value(saved).unwrap())
}

const WAITING: &str = "new?h=1&wait=25";

#[test]
fn a_session_that_finished_a_turn_off_screen_is_caught_up() {
    let mut rig = beside(&["two"]);
    finishes(&mut rig, "t2", 1);
    assert_eq!(rig.told(), [Told::Recall(session("two"))]);
    assert_eq!(rig.asked(), [WAITING]);
    rig.hear(chat::Event::Recalled(session("two"), read_before("5")));
    assert_eq!(rig.asked(), [WAITING, "new?h=5"], "without waiting");
    rig.says(
        "new?h=5",
        json!({"a": "5.0", "h": "7", "i": [{"d": "7.0", "k": "a", "x": "New"}]}),
    );
    let told = rig.told();
    let [Told::Save(saved, conversation)] = &told[..] else {
        panic!("{told:?}");
    };
    assert_eq!(*saved, session("two"));
    assert_eq!(conversation.have(), Some("7"));
    assert_eq!(conversation.entries().len(), 2);
    assert!(rig.m.chat(&session("two")).is_none(), "only on the disk");

    rig.at(600.0);
    assert!(rig.told().is_empty() && rig.asked() == [WAITING], "once");
    let event = rig.core.report("t2", StatusState::Working, 2);
    rig.step(event);
    assert!(rig.told().is_empty(), "nothing while it works");
    finishes(&mut rig, "t2", 2);
    assert_eq!(rig.told(), [Told::Recall(session("two"))]);
}

#[test]
fn a_session_never_read_here_isnt_fetched_and_holds_nothing_up() {
    let mut rig = beside(&["two", "three"]);
    finishes(&mut rig, "t2", 1);
    finishes(&mut rig, "t3", 2);
    rig.hear(chat::Event::Recalled(session("two"), None));
    let told = [Told::Recall(session("two")), Told::Recall(session("three"))];
    assert_eq!(rig.told(), told);
    rig.hear(chat::Event::Recalled(session("three"), read_before("5")));
    assert_eq!(rig.asked(), [WAITING, "new?h=5"]);
}

#[test]
fn sessions_are_caught_up_one_at_a_time_the_last_to_finish_first() {
    let mut rig = beside(&["two", "three", "four"]);
    rig.step(Event::Lost);
    for (address, turn) in [("t2", 3), ("t3", 9), ("t4", 6)] {
        let t = rig.core.terminals.get_mut(address).unwrap();
        (t.turn, t.status_ms) = (turn, Some(turn * 1000));
        t.status = Some(herdr_proto::Status {
            state: StatusState::Done,
            ..Default::default()
        });
    }
    back(&mut rig);
    for name in ["three", "four", "two"] {
        assert_eq!(rig.told(), [Told::Recall(session(name))], "{name}");
        rig.hear(chat::Event::Recalled(session(name), read_before("5")));
        let asked = rig.asked();
        let quiet = asked.iter().filter(|a| *a == "new?h=5").count();
        assert_eq!(quiet, 1, "{name}: {asked:?}");
        rig.says("new?h=5", json!({}));
    }
    assert!(rig.told().is_empty());
}

#[test]
fn what_he_waits_for_comes_before_the_other_sessions() {
    let mut rig = Rig::chatting();
    rig.told();
    let event = rig
        .core
        .label_elsewhere("t2", chat::LABEL, "1 two /tmp/two.sock");
    rig.step(event);
    rig.show("t2", true);
    rig.hear(chat::Event::Saved(key(), None));
    finishes(&mut rig, "t2", 1);
    assert!(rig.told().is_empty(), "the chat on screen is loading");
    let group = json!({"a": null, "h": "1", "i": [{"d": "1.0", "k": "g", "c": 2}]});
    rig.says("new", group);
    let told = rig.told();
    assert_eq!(told.last(), Some(&Told::Recall(session("two"))));
}

#[test]
fn a_lost_answer_is_asked_for_again_and_a_pi_thats_gone_isnt() {
    let mut rig = beside(&["two"]);
    finishes(&mut rig, "t2", 1);
    let recall = |rig: &mut Rig| {
        assert_eq!(rig.told(), [Told::Recall(session("two"))]);
        rig.hear(chat::Event::Recalled(session("two"), read_before("5")));
    };
    recall(&mut rig);
    rig.answer("new?h=5", Err(error(ErrorKind::Unavailable, "")));
    assert!(rig.told().is_empty());
    rig.at(1.0);
    recall(&mut rig);
    rig.answer("new?h=5", refused("broken"));
    rig.told();
    rig.at(2.9);
    assert!(rig.told().is_empty(), "not yet");
    rig.at(3.0);
    recall(&mut rig);
    rig.step(Event::Lost);
    back(&mut rig);
    recall(&mut rig);
    rig.answer("new?h=5", exited(7));
    rig.at(60.0);
    assert!(rig.told().is_empty());
    let event = rig
        .core
        .label_elsewhere("t2", chat::LABEL, "1 two /tmp/again.sock");
    rig.step(event);
    recall(&mut rig);
}

#[test]
fn a_session_opened_while_its_caught_up_goes_on_by_itself() {
    let mut rig = beside(&["two"]);
    finishes(&mut rig, "t2", 1);
    rig.told();
    rig.step(model::Action::ShowTab("tb2".into()));
    assert!(rig.told().is_empty(), "it's being read already");
    rig.hear(chat::Event::Recalled(session("two"), read_before("5")));
    assert!(rig.asked().contains(&"new?h=5&wait=25".to_owned()));
    let chat = rig.m.chat(&session("two")).unwrap();
    assert!(chat.loaded());

    let mut rig = beside(&["two"]);
    finishes(&mut rig, "t2", 1);
    rig.hear(chat::Event::Recalled(session("two"), read_before("5")));
    rig.step(model::Action::ShowTab("tb2".into()));
    rig.says("new?h=5", json!({}));
    assert!(
        rig.asked().contains(&"new?h=5&wait=25".to_owned()),
        "at once: {:?}",
        rig.asked()
    );
}

#[test]
fn a_session_he_reads_as_its_terminal_isnt_caught_up() {
    let mut rig = beside(&["two"]);
    rig.show("t2", false);
    finishes(&mut rig, "t2", 1);
    assert!(rig.told().is_empty());
}

#[test]
fn a_window_that_isnt_in_front_goes_on_asking_only_on_a_desktop() {
    for unfocused in [false, true] {
        let mut rig = Rig::opened();
        rig.m.set_chats_unfocused(unfocused);
        rig.says("new", json!({"a": null, "h": "1", "i": []}));
        rig.step(Event::WindowActive(false));
        rig.core.now = 25.0;
        rig.says("new", json!({}));
        assert_eq!(rig.asked().len(), usize::from(unfocused));
    }
}

#[test]
fn nothing_is_caught_up_before_its_known_whats_on_screen() {
    let mut rig = beside(&["two"]);
    finishes(&mut rig, "t2", 1);
    rig.told();
    let mut m = Model::with_view("window", rig.m.saved_view());
    m.step(0.0, Event::Connected);
    m.step(
        0.0,
        Event::Core(CoreInfo {
            id: "core-1".into(),
            ..Default::default()
        }),
    );
    let effects = m.step(0.0, rig.core.snapshot());
    assert!(m.chat_offered("t2").is_some() && m.shown_tab().is_none());
    let recalls = |e: &Effect| matches!(e, Effect::Chat(Told::Recall(_)));
    assert!(!effects.list.iter().any(recalls));
}

#[test]
fn beside_the_focused_chat_another_is_read_without_a_request_that_waits() {
    let mut rig = Rig::opened();
    rig.says("new", json!({"a": null, "h": "1", "i": []}));
    rig.told();
    let both = tab("tb1", vec![pane("p1", "t1"), pane("p2", "t2")]);
    let both = doc(vec![space("sp1", vec![both])]);
    let event = rig.core.write_elsewhere(None, both);
    rig.step(event);
    let event = rig
        .core
        .label_elsewhere("t2", chat::LABEL, "1 two /tmp/two.sock");
    rig.step(event);
    rig.show("t2", true);
    rig.hear(chat::Event::Saved(session("two"), read_before("5")));
    assert_eq!(rig.asked(), [WAITING, "new?h=5"]);
    rig.says("new?h=5", json!({}));
    rig.at(100.0);
    assert_eq!(rig.asked(), [WAITING], "its Pi rests");

    let event = rig.core.report("t2", StatusState::Working, 1);
    rig.step(event);
    assert_eq!(rig.asked(), [WAITING, "new?h=5"]);
    rig.says("new?h=5", json!({}));
    assert_eq!(rig.asked(), [WAITING]);
    assert!(rig.rest.contains(&Effect::WakeAt(102.0)));
    rig.at(101.9);
    assert_eq!(rig.asked(), [WAITING]);
    rig.at(102.0);
    assert_eq!(rig.asked(), [WAITING, "new?h=5"], "while it works");
    rig.says("new?h=5", json!({}));
    let event = rig.core.report("t2", StatusState::Idle, 1);
    rig.step(event);
    assert_eq!(rig.asked(), [WAITING, "new?h=5"], "it finished");
    rig.answer("new?h=5", refused("broken"));
    assert_eq!(rig.asked(), [WAITING]);
    rig.at(103.0);
    assert_eq!(rig.asked(), [WAITING, "new?h=5"], "asked again");
    rig.says("new?h=5", json!({}));
    rig.at(200.0);
    assert_eq!(rig.asked(), [WAITING]);

    rig.step(model::Action::FocusPane("p2".into()));
    assert_eq!(rig.asked(), [WAITING, "new?h=5&wait=25"]);
    rig.at(225.0);
    rig.says("new?h=1", json!({}));
    assert_eq!(rig.asked(), ["new?h=5&wait=25"], "one waits");
}

#[test]
fn a_session_open_in_two_panes_is_asked_about_once() {
    let mut rig = Rig::opened();
    rig.says("new", json!({"a": null, "h": "1", "i": []}));
    let both = tab("tb1", vec![pane("p1", "t1"), pane("p2", "t2")]);
    let both = doc(vec![space("sp1", vec![both])]);
    let event = rig.core.write_elsewhere(None, both);
    rig.step(event);
    let again = format!("1 {SESSION} /tmp/again.sock");
    let event = rig.core.label_elsewhere("t2", chat::LABEL, &again);
    rig.step(event);
    for now in [1.0, 2.0, 3.0] {
        rig.at(now);
        assert_eq!(rig.asked(), [WAITING]);
    }
    rig.at(30.0);
    rig.says("new", json!({}));
    assert_eq!(rig.asked(), [WAITING]);

    rig.step(model::Action::FocusPane("p2".into()));
    rig.at(31.0);
    assert_eq!(rig.asked(), [WAITING, WAITING], "the other pane's Pi");
    rig.says("new", json!({}));
    rig.at(32.0);
    assert_eq!(rig.asked(), [WAITING]);
    let (_, exec) = &rig.core.held[0];
    assert!(exec.argv.contains(&"/tmp/again.sock".to_owned()));
}

/// On `t2`, with the session open in `t1` too.
fn open_twice() -> Rig {
    let mut rig = reading();
    let again = format!("1 {SESSION} /tmp/again.sock");
    let event = rig.core.label_elsewhere("t2", chat::LABEL, &again);
    rig.step(event);
    rig.step(model::Action::ShowTab("tb2".into()));
    rig
}

/// The sockets of the messages that are out.
fn sent_to(rig: &Rig) -> Vec<String> {
    let held = rig.core.held.iter().map(|(_, e)| &e.argv);
    let sends = held.filter(|argv| argv.last().is_some_and(|u| u.ends_with("/send")));
    sends
        .map(|argv| argv.iter().find(|a| a.ends_with(".sock")).unwrap().clone())
        .collect()
}

#[test]
fn a_message_goes_to_the_terminal_it_was_written_in_and_to_no_other_pi() {
    let mut rig = open_twice();
    write(&mut rig, "Hi");
    assert_eq!(sent_to(&rig), ["/tmp/again.sock"]);
    rig.step(model::Action::ShowTab("tb1".into()));
    rig.answer("/send", Err(error(ErrorKind::Unavailable, "")));
    rig.at(1.0);
    assert_eq!(sent_to(&rig), ["/tmp/again.sock"], "it may have it");
}

#[test]
fn a_message_for_a_pi_thats_gone_goes_to_the_other_with_its_session() {
    let mut rig = open_twice();
    write(&mut rig, "Hi");
    let id = sending(&rig)[0]["n"].clone();
    rig.answer("/send", exited(7));
    rig.at(1.0);
    let first = Feed::parse(LABEL).unwrap().socket;
    assert_eq!(sent_to(&rig), [first]);
    assert_eq!(sending(&rig)[0]["n"], id);
    rig.says("/send", json!({"st": "held"}));
    rig.at(60.0);
    assert!(sent_to(&rig).is_empty());
}

#[test]
fn with_both_pis_gone_a_message_is_tried_ever_less_often() {
    for file in [None, Some("shot.png")] {
        let mut rig = open_twice();
        rig.told();
        if let Some(name) = file {
            rig.hear(chat::Event::Attach(key(), vec![Attached::new(name)]));
        }
        write(&mut rig, "Hi");
        if file.is_some() {
            let (token, _, address) = upload(&mut rig);
            assert_eq!(address, "t2");
            rig.hear(chat::Event::Uploaded(
                key(),
                token,
                Ok("/f/shot.png".into()),
            ));
        }
        let first = Feed::parse(LABEL).unwrap().socket;
        let sockets = ["/tmp/again.sock", &first];
        let mut now = 0.0;
        let waits = [1.0, 2.0, 4.0, 8.0, 16.0, 30.0, 30.0];
        for (i, wait) in waits.into_iter().enumerate() {
            assert_eq!(sent_to(&rig), [sockets[i % 2]], "{file:?} {wait}");
            rig.answer("/send", exited(7));
            rig.at(now + wait - 0.1);
            assert!(sent_to(&rig).is_empty(), "{file:?} {wait}: not yet");
            now += wait;
            rig.at(now);
        }
        let again = |t: &Told| matches!(t, Told::Upload { .. });
        assert!(!rig.told().iter().any(again), "the file is there");
    }
}

#[test]
fn a_file_whose_terminal_closed_is_sent_again() {
    let mut rig = open_twice();
    rig.told();
    rig.hear(chat::Event::Attach(key(), vec![Attached::new("shot.png")]));
    write(&mut rig, "Hi");
    let (token, ..) = upload(&mut rig);
    rig.hear(chat::Event::Uploaded(
        key(),
        token,
        Ok("/f/shot.png".into()),
    ));
    rig.answer("/send", exited(7));
    rig.step(Event::Lost);
    rig.core.terminals.remove("t2");
    back(&mut rig);
    rig.at(1.0);
    let (token, _, address) = upload(&mut rig);
    assert_eq!(address, "t1");
    rig.hear(chat::Event::Uploaded(
        key(),
        token,
        Ok("/g/shot.png".into()),
    ));
    assert_eq!(sending(&rig)[0]["x"], "/g/shot.png Hi");
}
