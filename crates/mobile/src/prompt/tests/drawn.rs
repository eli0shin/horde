use terminal::{CellFlags, Snapshot};
use unicode_segmentation::UnicodeSegmentation;

use super::*;

const TEXT: &str = "whats the state of the build? i think the worker stopped and nobody noticed so \
    check it and tell me what is left to do, then start the next one if it is unblocked and dont \
    merge anything until i have looked at it myself";

const FRAMES_A_KEY: usize = 7;

/// The rows of the prompt's lines, and where in it each starts.
fn rows(text: &str, width: usize) -> Vec<(usize, &str)> {
    let mut at = 0;
    let mut rows = Vec::new();
    for line in text.split('\n') {
        for row in wrap(line, width) {
            rows.push((at, row));
            at += row.len();
        }
        at += 1;
    }
    rows
}

/// Rows of a line as Pi wraps it: the last space before a word that doesn't fit ends a row.
fn wrap(line: &str, width: usize) -> Vec<&str> {
    let mut rows = Vec::new();
    let (mut start, mut space) = (0, None);
    for (at, c) in line.char_indices() {
        let wide = |from: usize| line[from..at + c.len_utf8()].chars().count() > width;
        if wide(start) {
            let next = space.filter(|&s| !wide(s)).unwrap_or(at);
            rows.push(&line[start..next]);
            (start, space) = (next, None);
        }
        let next = line[at + c.len_utf8()..].chars().next();
        if c == ' ' && next.is_some_and(|n| n != ' ') {
            space = Some(at + 1);
        }
    }
    rows.push(&line[start..]);
    rows
}

/// The prompt's rows, and its cursor's row and column among them.
fn prompt(before: &str, after: &str, cols: usize) -> (Vec<String>, (usize, usize)) {
    let text = format!("{before}{after}");
    let rows = rows(&text, cols - 1);
    let mut cursor = (0, 0);
    for (y, &(start, _)) in rows.iter().enumerate() {
        if start <= before.len() {
            cursor = (y, before[start..].chars().count());
        }
    }
    (
        rows.iter().map(|(_, r)| r.trim_end().to_owned()).collect(),
        cursor,
    )
}

/// What Pi draws, with its prompt's border on row 3.
pub fn frame(cols: usize, before: &str, after: &str) -> Vec<u8> {
    let text = format!("{before}{after}");
    let (_, (row, col)) = prompt(before, after, cols);
    let border = "─".repeat(cols);
    let mut out = format!("\x1b[?2026h\x1b[?7l\x1b[H\x1b[Jreply\x1b[3;1H{border}");
    let rows = rows(&text, cols - 1);
    let last = rows.len() - 1;
    for (y, (start, text)) in rows.into_iter().enumerate() {
        out += &format!("\x1b[{};1H", y + 4);
        if y == row {
            let (head, tail) = text.split_at(before.len() - start);
            let on = tail.graphemes(true).next().unwrap_or(" ");
            let rest = tail.get(on.len()..).unwrap_or("");
            out += &format!("{head}\x1b[7m{on}\x1b[27m{rest}");
        } else {
            out += text;
        }
        if y == last {
            out += &format!("\x1b[{};1H{border}", y + 5);
        }
    }
    out += &format!("\x1b[{};{}H\x1b[?25l\x1b[?2026l", row + 4, col + 1);
    out.into_bytes()
}

fn shown<H: Horde>(phone: &Rig<H>) -> &Snapshot {
    phone.horde.shown()
}

pub fn drawn<H: Horde>(phone: &Rig<H>) -> &Snapshot {
    phone.horde.drawn()
}

/// The prompt as `snapshot` has it.
pub fn read(snapshot: &Snapshot) -> (Vec<String>, (usize, usize)) {
    let rows = (3..snapshot.screen.len()).map(|y| snapshot.line(y));
    let rows: Vec<String> = rows.take_while(|row| !row.starts_with('─')).collect();
    let (col, row) = snapshot.cursor.position.unwrap();
    let cursor = &snapshot.screen[usize::from(row)].cells;
    let inverse = |cell: &terminal::Cell| cell.flags.contains(CellFlags::INVERSE);
    assert_eq!(
        cursor.iter().filter(|c| inverse(c)).count(),
        1,
        "one cursor"
    );
    assert!(inverse(&cursor[usize::from(col)]), "drawn at the cursor");
    (rows, (usize::from(row) - 3, usize::from(col)))
}

/// Types into a Pi that draws, checking that each frame is one Pi would draw.
struct Typist {
    phone: Phone,
    cols: usize,
    before: String,
    after: String,
    could: Vec<(Vec<String>, (usize, usize))>,
    at_once: usize,
    keys: usize,
}

impl Typist {
    fn new(lag: usize) -> Typist {
        let mut phone = Phone::new(lag);
        phone.draws = true;
        phone.pi_has("", "");
        let cols = phone.horde.cols();
        let mut typist = Typist {
            phone,
            cols,
            before: String::new(),
            after: String::new(),
            could: Vec::new(),
            at_once: 0,
            keys: 0,
        };
        typist.pi_has("", "");
        typist
    }

    fn pi_has(&mut self, before: &str, after: &str) {
        self.phone.pi_has(before, after);
        self.expects(before, after);
        self.could.drain(..self.could.len() - 1);
    }

    fn expects(&mut self, before: &str, after: &str) {
        (self.before, self.after) = (before.into(), after.into());
        self.could.push(prompt(before, after, self.cols));
    }

    fn key(&mut self, c: char) {
        let (mut before, mut after) = (self.before.clone(), self.after.clone());
        match c {
            BACKSPACE => drop(before.pop()),
            '\n' => (before, after) = Default::default(),
            c => before.push(c),
        }
        self.expects(&before, &after);
        self.phone.does(|field| field.insert(&c.to_string()));
        self.keys += 1;
        self.at_once += usize::from(read(drawn(&self.phone)) == *self.could.last().unwrap());
        self.check();
        for _ in 1..FRAMES_A_KEY {
            self.phone.frame();
            self.check();
        }
    }

    fn check(&self) {
        let now = read(drawn(&self.phone));
        assert!(self.could.contains(&now), "never Pi's: {now:#?}");
    }

    fn types(&mut self, text: &str) {
        text.chars().for_each(|c| self.key(c));
    }

    fn settles(&mut self) {
        for _ in 0..4 * self.phone.lag + 60 {
            self.phone.frame();
            self.check();
        }
        let last = self.could.last().unwrap();
        assert_eq!(read(drawn(&self.phone)), *last);
        assert_eq!(read(shown(&self.phone)), *last);
    }

    /// The share of keys drawn in the frame they were typed in.
    fn at_once(&self) -> f64 {
        self.at_once as f64 / self.keys as f64
    }
}

fn with_typos(text: &str) -> String {
    let mut typed = String::new();
    for (i, c) in text.chars().enumerate() {
        if i % 13 == 12 {
            typed.extend(['x', 'y', BACKSPACE, BACKSPACE]);
        }
        typed.push(c);
    }
    typed
}

pub fn is_ahead<H: Horde>(phone: &Rig<H>) -> bool {
    drawn(phone) != shown(phone)
}

pub fn text(snapshot: &Snapshot) -> String {
    read(snapshot).0.join(" ")
}

#[test]
fn letters_are_drawn_at_once_and_as_pi_then_draws_them() {
    for lag in [6, 14, 40] {
        let mut typist = Typist::new(lag);
        typist.types(&with_typos(TEXT));
        let rows = typist.could.windows(2);
        let wraps = rows.filter(|w| w[0].0.len() != w[1].0.len()).count();
        let round_trip = 2 * lag / FRAMES_A_KEY + 1;
        let waited = typist.keys - typist.at_once;
        typist.settles();
        assert_eq!(typist.phone.before, TEXT);
        assert!(wraps > 5);
        assert!(
            waited <= wraps * (round_trip + 1),
            "lag {lag}: {waited} letters waited for {wraps} wraps"
        );
    }
}

#[test]
fn on_a_fast_connection_only_pi_draws() {
    let mut typist = Typist::new(1);
    typist.phone.types("settle in");
    typist.phone.wait();
    for c in with_typos(TEXT).chars() {
        typist.phone.does(|field| field.insert(&c.to_string()));
        for _ in 0..6 {
            assert!(!is_ahead(&typist.phone));
            typist.phone.frame();
        }
    }
    typist.phone.wait();
    assert_eq!(typist.phone.before, format!("settle in{TEXT}"));
}

#[test]
fn a_fast_connection_that_turns_slow_draws_at_once_from_then_on() {
    let mut typist = Typist::new(1);
    typist.types("quick");
    typist.phone.lag = 20;
    typist.types(" slow");
    assert_eq!(text(drawn(&typist.phone)), "quick slow");
    assert!(is_ahead(&typist.phone));
    typist.settles();
}

#[test]
fn in_the_middle_of_a_line_the_rest_moves_along() {
    let mut typist = Typist::new(20);
    typist.pi_has("fix the ", "bug — now");
    typist.types("bax\u{8}\u{8}ig ");
    assert_eq!(text(drawn(&typist.phone)), "fix the big bug — now");
    assert!(typist.at_once() > 0.99);
    typist.settles();

    let words = "word ".repeat(typist.cols / 5 + 3);
    let (before, after) = words.split_at(words.len() - 12);
    typist.pi_has(before, after);
    typist.types("a \u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}bc de");
    typist.settles();
}

#[test]
fn a_word_that_may_go_back_to_the_row_above_waits_for_pi() {
    let mut typist = Typist::new(20);
    let row = "a".repeat(typist.cols - 6);
    typist.pi_has(&format!("{row} bcdefg"), "");
    typist.types("\u{8}\u{8}\u{8}\u{8}hijk lm\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}\u{8}");
    typist.settles();
    typist.pi_has(&format!("{row} b"), "cdefg");
    typist.types(" x y");
    typist.settles();
}

#[test]
fn pis_text_is_right_when_it_isnt_what_was_typed() {
    let mut typist = Typist::new(20);
    typist.types("yes do");
    typist.phone.wait();
    typist.phone.before = "from history".into();
    typist.phone.pi_says();
    typist.phone.types("it");
    assert_eq!(text(drawn(&typist.phone)), "yes doit", "a wrong guess");
    for _ in 0..200 {
        typist.phone.frame();
        let now = text(drawn(&typist.phone));
        let (guess, pis) = ("yes doit", "from historyit");
        let could = now == guess || now == "yes do" || pis.starts_with(&now);
        assert!(could, "{now}");
    }
    assert_eq!(text(shown(&typist.phone)), "from historyit");
    assert!(!is_ahead(&typist.phone));
    typist.phone.types(" now");
    assert_eq!(text(drawn(&typist.phone)), "from historyit now");
}

#[test]
fn a_letter_pi_never_takes_goes_away() {
    let mut typist = Typist::new(10);
    typist.types("yes");
    typist.phone.wait();
    typist.phone.does(|field| field.insert("x"));
    typist.phone.up.clear();
    assert_eq!(text(drawn(&typist.phone)), "yesx");
    (0..200).for_each(|_| typist.phone.frame());
    assert_eq!(text(drawn(&typist.phone)), "yes");
    typist.phone.types("!");
    assert_eq!(text(drawn(&typist.phone)), "yes!");
}

#[test]
fn letters_lost_with_the_connection_stay_drawn_until_pi_has_them() {
    for goes_quiet in [false, true] {
        let mut typist = Typist::new(20);
        typist.types("draft");
        typist.phone.wait();
        typist.phone.types(" lost");
        typist.phone.up.clear();
        let mut typed = "draft lost".to_owned();
        if goes_quiet {
            typist.phone.stops_answering();
            typist.phone.types(" kept");
            typist.phone.wait();
            typed += " kept";
        }
        typist.phone.reconnects();
        (0..2).for_each(|_| typist.phone.frame());
        typist.phone.horde.says(PI, Said::Repaint);
        let (before, after) = (&typist.phone.before, &typist.phone.after);
        let repaint = frame(typist.cols, before, after);
        typist.phone.horde.says(PI, Said::Screen(repaint));
        for _ in 0..300 {
            typist.phone.frame();
            assert_eq!(text(drawn(&typist.phone)), typed, "{goes_quiet}");
        }
        assert_eq!(typist.phone.before, typed);
        typist.phone.types(" more");
        assert_eq!(text(drawn(&typist.phone)), format!("{typed} more"));
    }
}

#[test]
fn letters_held_for_a_connection_that_comes_back_stay_drawn() {
    let mut typist = Typist::new(20);
    typist.types("draft");
    typist.phone.stops_answering();
    typist.types(" and then more");
    assert_eq!(text(drawn(&typist.phone)), "draft and then more");
    (0..300).for_each(|_| typist.phone.frame());
    assert_eq!(text(drawn(&typist.phone)), "draft and then more");
    typist.phone.answers_again();
    typist.settles();
}

#[test]
fn commands_files_and_what_follows_a_return_wait_for_pi() {
    let mut typist = Typist::new(20);
    typist.types("/mo");
    assert_eq!(text(drawn(&typist.phone)), "");
    typist.settles();
    typist.pi_has("", "");
    typist.types("see @sr");
    assert_eq!(text(drawn(&typist.phone)), "see");
    typist.settles();
    typist.pi_has("", "");
    typist.types("yes\nno");
    assert_eq!(text(drawn(&typist.phone)), "yes");
    typist.settles();
    typist.types("w");
    assert_eq!(text(drawn(&typist.phone)), "now");
    typist.settles();
    typist.pi_has("", "");
    typist.types("a👍b");
    assert_eq!(text(drawn(&typist.phone)), "a");
}

#[test]
fn after_an_arrow_letters_are_drawn_again_within_a_round_trip() {
    let mut typist = Typist::new(20);
    typist.pi_has("fix ", "bug");
    press(&mut typist.phone, Key::Up);
    typist.phone.slow = 6;
    typist.phone.types("the b");
    assert!(!is_ahead(&typist.phone));
    typist.phone.types("ig ");
    assert_eq!(text(drawn(&typist.phone)), "fix the big bug");
}

#[test]
fn letters_already_drawn_stay_when_another_key_follows() {
    type Other<'a> = (&'a str, &'a dyn Fn(&mut Phone));
    let others: [Other; 4] = [
        ("an arrow", &|phone| press(phone, Key::Up)),
        ("escape", &|phone| press(phone, Key::Escape)),
        ("ctrl-e", &|phone| phone.ctrl('e')),
        ("another terminal", &|phone| {
            phone.focus(SHELL);
            phone.types("ls");
        }),
    ];
    for (case, other) in others {
        let mut typist = Typist::new(20);
        typist.types("fix ");
        typist.phone.wait();
        typist.phone.types("the bug");
        other(&mut typist.phone);
        for _ in 0..200 {
            typist.phone.frame();
            assert_eq!(text(drawn(&typist.phone)), "fix the bug", "{case}");
        }
        assert!(!is_ahead(&typist.phone), "{case}");
        typist.phone.focus(PI);
        typist.phone.wait();
        typist.phone.types("s");
        assert_eq!(text(drawn(&typist.phone)), "fix the bugs", "{case}");
    }
}

#[test]
fn a_backspace_too_many_brings_nothing_back() {
    let mut typist = Typist::new(20);
    typist.types("hi");
    typist.phone.wait();
    typist.phone.types("\u{8}\u{8}\u{8}\u{8}");
    for _ in 0..200 {
        typist.phone.frame();
        assert_eq!(text(drawn(&typist.phone)), "");
    }
    typist.phone.types("yo");
    assert_eq!(text(drawn(&typist.phone)), "yo");
}

#[test]
fn a_menu_in_pi_draws_nothing_ahead() {
    let mut phone = Phone::new(20);
    phone.draws = true;
    phone.pi_has("draft", "");
    phone.focus = false;
    phone.pi_has("draft", "");
    phone.types("abc");
    assert!(!is_ahead(&phone));
}
