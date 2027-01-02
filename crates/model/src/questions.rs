use std::collections::{BTreeMap, BTreeSet};

use herdr_proto::RpcError;
use herdr_proto::methods::{ExecResult, MachineExec};
use serde_json::Value;

pub const COMMAND: &str = "pi-questions";
pub const TIMEOUT: f64 = 30.0;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Key {
    pub machine: Option<String>,
    pub store: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asking {
    pub key: Key,
    pub address: String,
    pub name: String,
    pub question: String,
    pub asked_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Context {
    Loading,
    Text(String),
    Missing(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Leaving {
    Checking,
    Withdrawn(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub asking: Asking,
    pub leaving: Leaving,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Behind {
    pub(crate) key: Key,
    pub(crate) address: String,
    pub(crate) file: String,
    pub(crate) on_file: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Oldest,
    Agent(String),
    Question(Key),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lookup {
    List(Option<String>),
    Get(Key),
    Answer(Key),
}

impl Lookup {
    pub fn exec(&self, answer: Option<&str>) -> MachineExec {
        let (machine, args): (&Option<String>, Vec<&str>) = match self {
            Lookup::List(machine) => (machine, vec!["list"]),
            Lookup::Get(key) => (&key.machine, vec!["get", &key.store, &key.id]),
            Lookup::Answer(key) => (&key.machine, vec!["answer", &key.store, &key.id]),
        };
        let mut exec = MachineExec {
            argv: std::iter::once(COMMAND)
                .chain(args)
                .map(str::to_owned)
                .collect(),
            on: machine.clone(),
            timeout: Some(TIMEOUT),
            ..Default::default()
        };
        if let Some(answer) = answer {
            exec.set_input(answer.as_bytes());
        }
        exec
    }
}

pub fn asking(list: &crate::agents::List) -> Vec<Asking> {
    let mut asking = Vec::new();
    for card in &list.cards {
        let Some(watch) = &card.watch else {
            continue;
        };
        asking.extend(watch.open_questions().iter().map(|q| Asking {
            key: Key {
                machine: herdr_shared::machine_of(&card.address).map(str::to_owned),
                store: q.store.clone(),
                id: q.id.clone(),
            },
            address: card.address.clone(),
            name: card.title.clone(),
            question: q.question.clone(),
            asked_ms: q.asked_ms,
        }));
    }
    asking
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Questions {
    open: Vec<Asking>,
    contexts: BTreeMap<Key, Context>,
    listing: BTreeMap<Option<String>, BTreeSet<Key>>,
    drafts: BTreeMap<Key, String>,
    sending: BTreeSet<Key>,
    selected: Option<Key>,
    held: Option<Held>,
}

/// What he has written and read, by the keys another core's model has for the same questions.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Moving {
    pub(crate) selected: Option<Key>,
    drafts: BTreeMap<Key, String>,
    contexts: BTreeMap<Key, Context>,
    /// How many answers were on their way to questions that may still be open.
    pub(crate) unsent: usize,
}

impl Questions {
    /// With `showing`, `None` unless the question on screen is open `there` too.
    pub(crate) fn moving(
        &self,
        there: &Questions,
        showing: bool,
        key: impl Fn(&Key) -> Option<Key>,
    ) -> Option<Moving> {
        let open = |k: &Key| key(k).filter(|k| there.is_open(k));
        let selected = match self.shown().filter(|_| showing) {
            Some(_) if self.held.is_some() => return None,
            Some(shown) => Some(open(&shown.key)?),
            None => None,
        };
        let drafts = self.drafts.iter();
        let contexts = self.contexts.iter();
        let sending = self.sending.iter();
        let unsent = sending.filter(|k| key(k).is_none_or(|k| there.is_open(&k)));
        let known = contexts.filter(|(_, c)| matches!(c, Context::Text(_)));
        Some(Moving {
            selected,
            unsent: unsent.count(),
            drafts: drafts
                .filter_map(|(k, d)| Some((open(k)?, d.clone())))
                .collect(),
            contexts: known
                .filter_map(|(k, c)| Some((open(k)?, c.clone())))
                .collect(),
        })
    }

    pub(crate) fn go_on(&mut self, moving: Moving) {
        self.selected = moving.selected;
        self.drafts.extend(moving.drafts);
        self.contexts.extend(moving.contexts);
    }

    pub fn open(&self) -> &[Asking] {
        &self.open
    }

    pub fn listed(&self) -> Vec<&Asking> {
        self.open
            .iter()
            .filter(|a| !self.sending.contains(&a.key))
            .collect()
    }

    pub fn longest_waiting(&self) -> Option<&Asking> {
        self.listed().into_iter().min_by_key(|a| a.asked_ms)
    }

    pub fn shown(&self) -> Option<&Asking> {
        if let Some(held) = &self.held {
            return Some(&held.asking);
        }
        let key = self.selected.as_ref()?;
        self.listed().into_iter().find(|a| &a.key == key)
    }

    pub fn held(&self) -> Option<&Held> {
        self.held.as_ref()
    }

    /// Why the question on screen was withdrawn, if it was.
    pub fn withdrawn(&self) -> Option<&str> {
        match &self.held.as_ref()?.leaving {
            Leaving::Withdrawn(reason) => Some(reason),
            Leaving::Checking => None,
        }
    }

    pub fn context(&self, key: &Key) -> Context {
        self.contexts.get(key).cloned().unwrap_or(Context::Loading)
    }

    pub fn draft(&self, key: &Key) -> &str {
        self.drafts.get(key).map_or("", String::as_str)
    }

    pub fn has_draft(&self, key: &Key) -> bool {
        !self.draft(key).trim().is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.held.is_none() && self.listed().is_empty()
    }

    pub(crate) fn update(&mut self, mut open: Vec<Asking>, showing: bool) -> Vec<Lookup> {
        order(&mut open);
        let was = if showing && self.held.is_none() {
            self.shown().cloned()
        } else {
            None
        };
        self.open = open;
        let open = &self.open;
        self.sending.retain(|k| open.iter().any(|a| &a.key == k));
        let mut lookups = Vec::new();
        if let Some(was) = was
            && !self.is_open(&was.key)
        {
            lookups.push(Lookup::Get(was.key.clone()));
            self.held = Some(Held {
                asking: was,
                leaving: Leaving::Checking,
            });
        }
        if self.shown().is_none() {
            self.selected = None;
            if showing {
                self.select(&Target::Oldest);
            }
        }
        let keep = |questions: &Questions, k: &Key| {
            questions.is_open(k) || questions.held.as_ref().is_some_and(|h| &h.asking.key == k)
        };
        let drafts = std::mem::take(&mut self.drafts);
        self.drafts = drafts.into_iter().filter(|(k, _)| keep(self, k)).collect();
        let contexts = std::mem::take(&mut self.contexts);
        self.contexts = contexts
            .into_iter()
            .filter(|(k, _)| keep(self, k))
            .collect();
        if showing {
            lookups.extend(self.lookups());
        }
        lookups
    }

    pub(crate) fn open_on(&mut self, target: &Target) -> Vec<Lookup> {
        self.held = None;
        self.contexts
            .retain(|_, c| !matches!(c, Context::Missing(_)));
        self.select(target);
        self.lookups()
    }

    pub(crate) fn select(&mut self, target: &Target) {
        if self.held.take().is_some() {
            self.drop_held_draft();
        }
        let listed = self.listed();
        let pick = match target {
            Target::Oldest => None,
            Target::Agent(address) => oldest(listed.iter().filter(|a| &a.address == address)),
            Target::Question(key) => listed.iter().find(|a| &a.key == key).copied(),
        };
        self.selected = pick
            .or_else(|| oldest(listed.iter()))
            .map(|a| a.key.clone());
    }

    pub(crate) fn close(&mut self) {
        if self.held.take().is_some() {
            self.drop_held_draft();
        }
    }

    pub(crate) fn step(&mut self, by: isize) {
        let listed: Vec<Asking> = self.listed().into_iter().cloned().collect();
        if listed.is_empty() {
            return;
        }
        let n = listed.len() as isize;
        let next = match self.held.take() {
            Some(held) => {
                self.drafts.remove(&held.asking.key);
                let mut keys: Vec<&Asking> = listed.iter().collect();
                keys.push(&held.asking);
                order_refs(&mut keys);
                let at = keys
                    .iter()
                    .position(|a| a.key == held.asking.key)
                    .unwrap_or(0) as isize;
                let after = if by > 0 { at } else { at - 1 };
                after.rem_euclid(n)
            }
            None => {
                let at = listed
                    .iter()
                    .position(|a| Some(&a.key) == self.selected.as_ref())
                    .map_or(0, |i| i as isize);
                (at + by).rem_euclid(n)
            }
        };
        self.selected = Some(listed[next as usize].key.clone());
    }

    pub(crate) fn edit(&mut self, text: String) {
        let Some(key) = self.shown().map(|a| a.key.clone()) else {
            return;
        };
        if text.is_empty() {
            self.drafts.remove(&key);
        } else {
            self.drafts.insert(key, text);
        }
    }

    pub(crate) fn clear(&mut self) -> bool {
        if self.held.is_some() {
            return false;
        }
        let Some(key) = self.shown().map(|a| a.key.clone()) else {
            return false;
        };
        self.drafts.remove(&key);
        true
    }

    pub(crate) fn send(&mut self) -> Option<(Key, String)> {
        if self.held.is_some() {
            return None;
        }
        let key = self.shown()?.key.clone();
        let answer = self.draft(&key).trim().to_owned();
        if answer.is_empty() {
            return None;
        }
        self.sending.insert(key.clone());
        self.select(&Target::Oldest);
        Some((key, answer))
    }

    pub(crate) fn answered(
        &mut self,
        key: &Key,
        result: &Result<ExecResult, RpcError>,
    ) -> Option<String> {
        match result {
            Ok(r) if r.succeeded() => {
                self.drafts.remove(key);
                None
            }
            _ => {
                self.sending.remove(key);
                if self.selected.is_none() {
                    self.selected = Some(key.clone());
                }
                Some(failure(result))
            }
        }
    }

    pub(crate) fn got(&mut self, key: &Key, result: &Result<ExecResult, RpcError>) {
        let Some(held) = self.held.as_mut().filter(|h| &h.asking.key == key) else {
            return;
        };
        let state: Option<Value> = match result {
            Ok(r) if r.succeeded() => serde_json::from_str(&r.stdout_text()).ok(),
            _ => None,
        };
        let field = |k: &str| {
            state
                .as_ref()
                .and_then(|s| s.get(k))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        if field("state").as_deref() == Some("withdrawn") {
            held.leaving = Leaving::Withdrawn(field("reason").unwrap_or_default());
        } else {
            self.held = None;
            self.drafts.remove(key);
            self.select(&Target::Oldest);
        }
    }

    pub(crate) fn listed_on(
        &mut self,
        machine: &Option<String>,
        result: &Result<ExecResult, RpcError>,
    ) {
        let asked = self.listing.remove(machine).unwrap_or_default();
        let timed_out = matches!(result, Ok(r) if r.timed_out);
        let list = match result {
            Ok(r) if r.succeeded() => serde_json::from_str::<Value>(&r.stdout_text())
                .map_err(|_| format!("{COMMAND} list didn't answer JSON")),
            _ => Err(failure(result)),
        };
        let mut found = BTreeMap::new();
        if let Ok(Value::Array(items)) = &list {
            for item in items {
                let text = |k: &str| item.get(k).and_then(Value::as_str);
                if let (Some(store), Some(id)) = (text("orchestration"), text("id")) {
                    let key = Key {
                        machine: machine.clone(),
                        store: store.to_owned(),
                        id: id.to_owned(),
                    };
                    found.insert(key, text("context").unwrap_or("").to_owned());
                }
            }
        }
        let wanted: Vec<Key> = self
            .open
            .iter()
            .map(|a| &a.key)
            .chain(self.held.iter().map(|h| &h.asking.key))
            .filter(|k| &k.machine == machine && !self.contexts.contains_key(k))
            .cloned()
            .collect();
        for key in wanted {
            let context = match (found.remove(&key), &list) {
                (Some(text), _) => Context::Text(text),
                _ if !asked.contains(&key) => continue,
                (None, Ok(_)) => Context::Missing(format!("{COMMAND} list has no {}", key.id)),
                (None, Err(_)) if timed_out => continue,
                (None, Err(why)) => Context::Missing(why.clone()),
            };
            self.contexts.insert(key, context);
        }
    }

    pub(crate) fn lookups(&mut self) -> Vec<Lookup> {
        let mut wanted: BTreeMap<Option<String>, BTreeSet<Key>> = BTreeMap::new();
        for key in self.open.iter().map(|a| &a.key) {
            if !self.contexts.contains_key(key) && !self.listing.contains_key(&key.machine) {
                wanted
                    .entry(key.machine.clone())
                    .or_default()
                    .insert(key.clone());
            }
        }
        let machines: Vec<Option<String>> = wanted.keys().cloned().collect();
        self.listing.extend(wanted);
        machines.into_iter().map(Lookup::List).collect()
    }

    fn is_open(&self, key: &Key) -> bool {
        self.open.iter().any(|a| &a.key == key)
    }

    fn drop_held_draft(&mut self) {
        let open = &self.open;
        self.drafts.retain(|k, _| open.iter().any(|a| &a.key == k));
    }
}

fn failure(result: &Result<ExecResult, RpcError>) -> String {
    match result {
        Ok(r) if r.timed_out => format!("{COMMAND} took longer than {TIMEOUT} s"),
        Ok(r) => {
            let stderr = r.stderr_text();
            let reason = stderr.trim();
            if reason.is_empty() {
                format!(
                    "{COMMAND} exited {}",
                    r.code.map_or("on a signal".into(), |c| c.to_string())
                )
            } else {
                reason.to_owned()
            }
        }
        Err(e) => e.message.clone(),
    }
}

fn oldest<'a>(mut askings: impl Iterator<Item = &'a &'a Asking>) -> Option<&'a Asking> {
    let first = askings.next()?;
    Some(askings.fold(
        *first,
        |best, a| {
            if a.asked_ms < best.asked_ms { a } else { best }
        },
    ))
}

fn group_starts(askings: &[&Asking]) -> BTreeMap<String, u64> {
    let mut starts = BTreeMap::new();
    for a in askings {
        starts
            .entry(a.address.clone())
            .and_modify(|t: &mut u64| *t = (*t).min(a.asked_ms))
            .or_insert(a.asked_ms);
    }
    starts
}

fn order_refs(askings: &mut [&Asking]) {
    let starts = group_starts(askings);
    askings.sort_by(|a, b| {
        (starts[&a.address], &a.address, a.asked_ms, &a.key).cmp(&(
            starts[&b.address],
            &b.address,
            b.asked_ms,
            &b.key,
        ))
    });
}

fn order(askings: &mut Vec<Asking>) {
    let mut refs: Vec<&Asking> = askings.iter().collect();
    order_refs(&mut refs);
    let sorted: Vec<Asking> = refs.into_iter().cloned().collect();
    *askings = sorted;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(id: &str) -> Key {
        Key {
            machine: None,
            store: "o1".into(),
            id: id.into(),
        }
    }

    fn ask(address: &str, id: &str, asked_ms: u64) -> Asking {
        Asking {
            key: Key {
                store: format!("o-{address}"),
                ..key(id)
            },
            address: address.into(),
            name: address.into(),
            question: format!("{id}?"),
            asked_ms,
        }
    }

    fn ids(q: &Questions) -> Vec<String> {
        q.listed()
            .iter()
            .map(|a| format!("{}/{}", a.address, a.key.id))
            .collect()
    }

    #[test]
    fn questions_group_by_orchestrator_the_oldest_group_first_and_each_oldest_first() {
        let mut q = Questions::default();
        q.update(
            vec![
                ask("t2", "q1", 5),
                ask("t1", "q2", 30),
                ask("t1", "q1", 10),
                ask("t2", "q2", 40),
            ],
            false,
        );
        assert_eq!(ids(&q), ["t2/q1", "t2/q2", "t1/q1", "t1/q2"]);
    }

    #[test]
    fn the_longest_waiting_is_the_oldest_without_an_answer_on_its_way() {
        let mut q = Questions::default();
        assert_eq!(q.longest_waiting(), None);
        let all = vec![ask("t1", "q1", 10), ask("t2", "q1", 5), ask("t2", "q2", 20)];
        q.update(all.clone(), true);
        assert_eq!(q.longest_waiting(), Some(&all[1]));
        q.edit("yes".into());
        q.send();
        assert_eq!(q.longest_waiting(), Some(&all[0]));
        q.answered(&all[1].key, &exec(1, ""));
        assert_eq!(q.longest_waiting(), Some(&all[1]), "it wasn't sent");
    }

    fn exec(code: i32, stdout: &str) -> Result<ExecResult, RpcError> {
        use base64::Engine;
        Ok(ExecResult {
            code: Some(code),
            stdout: base64::engine::general_purpose::STANDARD.encode(stdout),
            ..Default::default()
        })
    }

    #[test]
    fn a_question_leaving_while_shown_is_held_until_moved_off_and_its_neighbours_follow() {
        let mut q = Questions::default();
        let all = vec![ask("t1", "q1", 1), ask("t1", "q2", 2), ask("t1", "q3", 3)];
        q.update(all.clone(), true);
        q.open_on(&Target::Question(all[1].key.clone()));
        q.edit("half".into());
        let lookups = q.update(vec![all[0].clone(), all[2].clone()], true);
        assert_eq!(lookups, [Lookup::Get(all[1].key.clone())]);
        assert_eq!(q.shown().map(|a| a.key.id.as_str()), Some("q2"));
        assert_eq!(q.send(), None, "nothing goes to a question that left");
        q.got(
            &all[1].key,
            &exec(0, r#"{"state":"withdrawn","reason":"Settled."}"#),
        );
        let held = q.held().expect("held");
        assert_eq!(held.leaving, Leaving::Withdrawn("Settled.".into()));
        assert_eq!(q.draft(&all[1].key), "half");
        assert!(!q.clear(), "a withdrawn draft is read-only");
        assert_eq!(q.draft(&all[1].key), "half");
        q.step(1);
        assert_eq!(q.shown().map(|a| a.key.id.as_str()), Some("q3"), "after it");
        assert!(q.held().is_none());
        assert_eq!(q.draft(&all[1].key), "", "its draft goes with it");

        q.update(all.clone(), true);
        q.select(&Target::Question(all[1].key.clone()));
        q.update(vec![all[0].clone(), all[2].clone()], true);
        q.step(-1);
        assert_eq!(
            q.shown().map(|a| a.key.id.as_str()),
            Some("q1"),
            "before it"
        );
    }

    #[test]
    fn clearing_empties_only_the_shown_questions_draft() {
        let mut q = Questions::default();
        let all = vec![ask("t1", "q1", 1), ask("t1", "q2", 2)];
        q.update(all.clone(), true);
        q.open_on(&Target::Question(all[1].key.clone()));
        q.edit("later".into());
        q.select(&Target::Question(all[0].key.clone()));
        q.edit("yes, after".into());
        assert!(q.clear());
        assert_eq!(q.draft(&all[0].key), "");
        assert!(!q.has_draft(&all[0].key));
        assert_eq!(q.draft(&all[1].key), "later");
        assert_eq!(q.send(), None, "and nothing is sent");
    }

    #[test]
    fn a_question_arriving_while_the_popup_shows_none_is_shown() {
        let mut q = Questions::default();
        q.open_on(&Target::Oldest);
        assert!(q.shown().is_none());
        q.update(vec![ask("t1", "q2", 2), ask("t1", "q1", 1)], true);
        assert_eq!(q.shown().map(|a| a.key.id.as_str()), Some("q1"));
    }

    #[test]
    fn a_question_that_left_unseen_or_was_answered_elsewhere_is_just_gone() {
        let mut q = Questions::default();
        let all = vec![ask("t1", "q1", 1), ask("t2", "q2", 2)];
        q.update(all.clone(), false);
        q.open_on(&Target::Agent("t2".into()));
        assert_eq!(q.shown().map(|a| a.key.id.as_str()), Some("q2"));
        q.update(vec![all[1].clone()], true);
        assert!(q.held().is_none(), "q1 wasn't on screen");
        q.update(vec![], true);
        q.got(&all[1].key, &exec(0, r#"{"state":"answered"}"#));
        assert!(q.is_empty());
    }

    #[test]
    fn contexts_come_from_one_list_per_machine_and_say_when_one_is_missing() {
        let mut q = Questions::default();
        let remote = |id: &str, t: u64| Asking {
            key: Key {
                machine: Some("box".into()),
                ..key(id)
            },
            ..ask("box/t9", id, t)
        };
        let all = vec![
            Asking {
                key: key("q1"),
                ..ask("t1", "q1", 1)
            },
            Asking {
                key: key("q2"),
                ..ask("t1", "q2", 2)
            },
            remote("q1", 3),
        ];
        q.update(all.clone(), false);
        let lookups = q.open_on(&Target::Oldest);
        assert_eq!(
            lookups,
            [Lookup::List(None), Lookup::List(Some("box".into()))]
        );
        assert_eq!(q.update(all.clone(), true), [], "already asked");
        q.listed_on(
            &None,
            &exec(0, r#"[{"orchestration":"o1","id":"q1","context":"Why."}]"#),
        );
        assert_eq!(q.context(&all[0].key), Context::Text("Why.".into()));
        assert_eq!(
            q.context(&all[1].key),
            Context::Missing("pi-questions list has no q2".into())
        );
        assert_eq!(q.context(&all[2].key), Context::Loading);
        q.listed_on(&Some("box".into()), &exec(127, ""));
        assert_eq!(
            q.context(&all[2].key),
            Context::Missing("pi-questions exited 127".into())
        );
        assert_eq!(
            q.open_on(&Target::Oldest),
            [Lookup::List(None), Lookup::List(Some("box".into()))],
            "opening again tries what failed"
        );
    }

    #[test]
    fn a_list_that_times_out_keeps_the_context_loading_and_is_asked_again() {
        let mut q = Questions::default();
        let asking = Asking {
            key: key("q1"),
            ..ask("t1", "q1", 1)
        };
        q.update(vec![asking.clone()], false);
        assert_eq!(q.open_on(&Target::Oldest), [Lookup::List(None)]);
        q.listed_on(
            &None,
            &Ok(ExecResult {
                timed_out: true,
                ..Default::default()
            }),
        );
        assert_eq!(q.context(&asking.key), Context::Loading);
        assert_eq!(q.lookups(), [Lookup::List(None)], "asked again");
        q.listed_on(
            &None,
            &exec(0, r#"[{"orchestration":"o1","id":"q1","context":"Why."}]"#),
        );
        assert_eq!(q.context(&asking.key), Context::Text("Why.".into()));
    }

    #[test]
    fn a_question_asked_while_its_machine_is_being_listed_waits_for_the_next_list() {
        let mut q = Questions::default();
        let first = Asking {
            key: key("q1"),
            ..ask("t1", "q1", 1)
        };
        let later = Asking {
            key: key("q2"),
            ..ask("t1", "q2", 2)
        };
        q.update(vec![first.clone()], false);
        assert_eq!(q.open_on(&Target::Oldest), [Lookup::List(None)]);
        assert_eq!(q.update(vec![first.clone(), later.clone()], true), []);
        q.listed_on(
            &None,
            &exec(0, r#"[{"orchestration":"o1","id":"q1","context":"Why."}]"#),
        );
        assert_eq!(q.context(&later.key), Context::Loading, "not asked for yet");
        assert_eq!(q.lookups(), [Lookup::List(None)]);
        q.listed_on(
            &None,
            &exec(
                0,
                r#"[{"orchestration":"o1","id":"q2","context":"Later."}]"#,
            ),
        );
        assert_eq!(q.context(&later.key), Context::Text("Later.".into()));
        assert_eq!(q.lookups(), []);
    }

    #[test]
    fn the_answer_goes_on_stdin_base64_as_machine_exec_takes_it() {
        let exec = Lookup::Answer(Key {
            machine: Some("box".into()),
            ..key("q3")
        })
        .exec(Some("yes\nship it"));
        assert_eq!(exec.argv, ["pi-questions", "answer", "o1", "q3"]);
        assert_eq!(exec.on.as_deref(), Some("box"));
        assert_eq!(exec.input.as_deref(), Some("eWVzCnNoaXAgaXQ="));
        let list = Lookup::List(None).exec(None);
        assert_eq!(
            (list.argv.as_slice(), list.input),
            (&["pi-questions".to_owned(), "list".to_owned()][..], None)
        );
        assert_eq!(
            list.timeout,
            Some(30.0),
            "a cold pi-questions on a busy machine"
        );
    }
}
