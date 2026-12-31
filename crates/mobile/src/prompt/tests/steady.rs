use super::*;

const TYPOS: [(&str, &str); 5] = [
    ("teh", "the"),
    ("adn", "and"),
    ("taht", "that"),
    ("jsut", "just"),
    ("wiht", "with"),
];

const TEXT: &str = "teh build is red adn taht means teh worker jsut stopped so start teh next one \
    wiht teh same branch adn tell me jsut what is left ";

const SHORT: &str = "teh build is red adn taht means ";

const FRAMES_A_KEY: usize = 7;

fn corrected(text: &str) -> String {
    let words = text.split(' ').map(|word| {
        let typo = TYPOS.iter().find(|(wrong, _)| *wrong == word);
        typo.map_or(word, |(_, right)| right)
    });
    words.collect::<Vec<_>>().join(" ")
}

impl<H: Horde> Rig<H> {
    /// Types without a pause, on a keyboard that corrects the word before each space.
    pub fn writes(&mut self, text: &str) {
        self.slow = FRAMES_A_KEY - 1;
        for c in text.chars() {
            let before = {
                let field = self.field.borrow();
                field.text_in(0..field.selection().start)
            };
            let word = before.rsplit(' ').next().unwrap_or_default();
            let typo = TYPOS.iter().find(|(wrong, _)| *wrong == word);
            if let Some((wrong, right)) = typo.filter(|_| c == ' ' && self.traits() == CORRECTS) {
                self.corrects(wrong, right);
            }
            self.types(&c.to_string());
        }
    }

    fn flickered(&self) -> bool {
        self.news.iter().any(|news| news.traits)
    }
}

#[test]
fn every_word_is_corrected_while_pi_prints_and_the_core_repaints() {
    for (lag, every) in [(1, 30), (12, 67), (40, 30), (90, 200)] {
        let case = format!("lag {lag}, a repaint each {every} frames");
        let mut phone = Phone::new(lag);
        phone.repaints_every = Some(every);
        phone.writes(TEXT);
        phone.repaints_every = None;
        phone.wait();
        assert_eq!(phone.before, corrected(TEXT), "{case}");
        assert_eq!(phone.text(), phone.before, "{case}");
        assert!(!phone.flickered(), "{case}");
    }
}

#[test]
fn every_word_is_corrected_in_a_pi_just_switched_to() {
    for lag in [1, 40] {
        for printed in [false, true] {
            for elsewhere in [OTHER, SHELL] {
                let case = format!("lag {lag}, printed {printed}, from {elsewhere}");
                let mut phone = Phone::new(lag);
                phone.pi_has("so ", "");
                phone.focus(elsewhere);
                phone.wait();
                phone.types("ls ");
                if printed {
                    phone.repaints();
                }
                phone.news.clear();
                phone.focus(PI);
                phone.frame();
                phone.frame();
                phone.writes(SHORT);
                phone.wait();
                let whole = format!("so {}", corrected(SHORT));
                assert_eq!(phone.before, whole, "{case}");
                assert_eq!(phone.text(), whole, "{case}");
                let switches = usize::from(elsewhere == SHELL);
                let traits = phone.news.iter().filter(|news| news.traits).count();
                assert_eq!(traits, switches, "{case}: {:?}", phone.news);
            }
        }
    }
}

#[test]
fn what_changed_in_pi_meanwhile_is_known_a_round_trip_after_switching_to_it() {
    for lag in [1, 12, 40] {
        let mut phone = Phone::new(lag);
        phone.pi_has("so ", "");
        phone.focus(OTHER);
        phone.wait();
        phone.before = "from the Mac ".into();
        phone.repaints();
        phone.news.clear();
        phone.focus(PI);
        let typed = "b".repeat(2 * lag / FRAMES_A_KEY + 3) + " ";
        phone.writes(&typed);
        assert_eq!(phone.text(), format!("from the Mac {typed}"));
        phone.writes("teh ");
        phone.wait();
        assert_eq!(phone.before, format!("from the Mac {typed}the "));
        assert!(!phone.flickered());
    }
}

#[test]
fn no_key_makes_autocorrect_wait_however_far_behind_pi_is() {
    type Presses<'a> = (&'a str, &'a dyn Fn(&mut Phone));
    let presses: [Presses; 9] = [
        ("an arrow", &|phone| press(phone, Key::Up)),
        ("two arrows", &|phone| {
            press(phone, Key::Up);
            press(phone, Key::Down);
        }),
        ("escape", &|phone| press(phone, Key::Escape)),
        ("ctrl-c", &|phone| phone.ctrl('c')),
        ("ctrl-e", &|phone| phone.ctrl('e')),
        ("return", &|phone| phone.types("\n")),
        ("a paste", &|phone| {
            phone.horde.paste("pasted ");
            phone.frame();
        }),
        ("a backspace held past the start", &|phone| {
            (0..9).for_each(|_| phone.does(Field::delete));
        }),
        ("Pi's own change", &|phone| {
            phone.types("x");
            phone.before = "from history ".into();
            phone.pi_says();
            phone.types(" ");
        }),
    ];
    for (how, presses) in presses {
        let mut phone = Phone::new(20);
        phone.pi_has("say ", "");
        phone.news.clear();
        phone.lag = 260;
        presses(&mut phone);
        phone.writes(SHORT);
        assert!(!phone.before.contains("build"), "{how}: Pi has it already");
        let typed = phone.text();
        assert!(typed.ends_with(&corrected(SHORT)), "{how}: {typed:?}");
        (0..3 * phone.lag).for_each(|_| phone.frame());
        let whole = &phone.before;
        assert!(whole.ends_with(&corrected(SHORT)), "{how}: {whole:?}");
        assert!(whole.ends_with(&phone.text()), "{how}: {:?}", phone.text());
        assert!(!phone.flickered(), "{how}: {:?}", phone.news);
    }
}

#[test]
fn letters_pi_took_out_itself_are_never_corrected_again() {
    let mut phone = Phone::new(20);
    phone.writes("say hello");
    phone.wait();
    phone.pi_has("", "");
    phone.does(Field::delete);
    assert_eq!(phone.text(), "");
    phone.types("teh");
    assert_eq!(phone.text(), "teh");
    phone.wait();
    phone.pi_has("wrote on the Mac", "");
    phone.ctrl('e');
    phone.types("adn");
    assert_eq!(phone.text(), "adn");
    phone.corrects("adn", "and");
    phone.wait();
    assert_eq!(phone.before, "wrote on the Macand");
}

pub fn active<H: Horde>(phone: &mut Rig<H>, active: bool) {
    phone.horde.active(active);
}

#[test]
fn a_draft_changed_elsewhere_meanwhile_loses_nothing_to_a_correction() {
    for lag in [1, 5, 40] {
        for repainted in [false, true] {
            for away in ["another session", "the background"] {
                for now in ["wrote hi", ""] {
                    let case = format!("lag {lag}, {repainted}, {away}, {now:?}");
                    let mut phone = Phone::new(lag);
                    phone.pi_has("", "");
                    phone.types("say te");
                    phone.wait();
                    match away {
                        "the background" => active(&mut phone, false),
                        _ => phone.focus(OTHER),
                    }
                    phone.wait();
                    phone.before = now.into();
                    if repainted {
                        phone.repaints();
                    }
                    match away {
                        "the background" => active(&mut phone, true),
                        _ => phone.focus(PI),
                    }
                    phone.writes("h teh ");
                    phone.wait();
                    assert_eq!(phone.before, format!("{now}h the "), "{case}");
                    assert_eq!(phone.text(), phone.before, "{case}");
                }
            }
        }
    }
}

#[test]
fn a_late_report_doesnt_say_what_the_word_typed_now_is() {
    for lag in (1..60).step_by(3) {
        let mut phone = Phone::new(lag);
        phone.writes("see @src/");
        phone.ctrl('e');
        phone.writes("teh ");
        phone.wait();
        assert_eq!(phone.before, "see @src/teh ", "lag {lag}");

        let mut phone = Phone::new(lag);
        phone.pi_has("say ", "");
        press(&mut phone, Key::Up);
        press(&mut phone, Key::Up);
        phone.writes("see @a teh build adn it ");
        phone.wait();
        assert_eq!(phone.before, "say see @a the build and it ", "lag {lag}");
    }
}

#[test]
fn a_space_ends_a_command_or_a_file_whatever_was_pressed_before_it() {
    for lag in [1, 12, 30, 60] {
        for pause in [0, 2 * lag + 5] {
            let case = format!("lag {lag}, pause {pause}");
            let mut phone = Phone::new(lag);
            phone.pi_has("so ", "");
            press(&mut phone, Key::Up);
            press(&mut phone, Key::Up);
            phone.writes("@a");
            (0..pause).for_each(|_| phone.frame());
            phone.writes(" teh build adn it ");
            phone.wait();
            assert_eq!(phone.before, "so @a the build and it ", "{case}");

            for start in ["see @src", "/mod"] {
                let mut phone = Phone::new(lag);
                phone.writes(start);
                (0..pause).for_each(|_| phone.frame());
                phone.ctrl('e');
                phone.writes("teh teh ");
                phone.does(Field::delete);
                phone.writes("adn it ");
                phone.wait();
                let whole = format!("{start}teh theadn it ");
                assert_eq!(phone.before, whole, "{case}");
            }
        }
    }
}

#[test]
fn a_space_taken_back_leaves_the_file_a_file() {
    let mut phone = Phone::new(260);
    phone.writes("see @src");
    phone.ctrl('e');
    phone.types(" \u{8}");
    phone.writes("teh ");
    assert_eq!(phone.text(), "teh ");
}

#[test]
fn a_shell_command_stays_one_through_its_spaces_and_other_keys() {
    for lag in [1, 30, 60] {
        let mut phone = Phone::new(lag);
        phone.raw = true;
        phone.writes("!gti ");
        phone.ctrl('e');
        phone.writes("teh teh ");
        phone.wait();
        assert_eq!(phone.before, "!gti teh teh ", "lag {lag}");

        for line in ["!cat ", "its second line "] {
            let mut phone = Phone::new(lag);
            phone.raw = true;
            phone.pi_has(line, "");
            press(&mut phone, Key::Up);
            press(&mut phone, Key::Up);
            phone.writes("@a");
            (0..2 * lag + 5).for_each(|_| phone.frame());
            phone.writes(" teh teh ");
            phone.wait();
            assert_eq!(phone.before, format!("{line}@a teh teh "), "lag {lag}");
        }
    }
}

type NewLine = (&'static str, fn(&mut Phone));

const NEW_LINES: [NewLine; 2] = [
    ("a hardware keyboard", Phone::new_line),
    ("the key bar's Shift", |phone| {
        phone.horde.shift();
        phone.types("\n");
    }),
];

#[test]
fn a_new_line_in_a_shell_command_leaves_it_one() {
    for (how, new_line) in NEW_LINES {
        for (lag, keys) in [(1, ""), (40, ""), (260, ""), (260, "e")] {
            let case = format!("{how}, lag {lag}, ctrl {keys:?}");
            let mut phone = Phone::new(lag);
            phone.raw = true;
            keys.chars().for_each(|key| phone.ctrl(key));
            phone.writes("!cat <<x ");
            new_line(&mut phone);
            phone.writes("teh ");
            assert_eq!(phone.traits(), RAW, "{case}");
            phone.wait();
            assert_eq!(phone.before, "teh ", "{case}");
        }
    }
}

#[test]
fn a_new_line_ends_a_command_or_a_file() {
    for (how, new_line) in NEW_LINES {
        for start in ["see @src", "/mod"] {
            for lag in [1, 40, 260] {
                let mut phone = Phone::new(lag);
                phone.writes(start);
                new_line(&mut phone);
                phone.writes("teh build adn ");
                phone.wait();
                let case = format!("{how}, {start}, lag {lag}");
                assert_eq!(phone.before, "the build and ", "{case}");
            }
        }
    }
}

#[test]
fn a_directory_picked_with_return_is_still_a_file() {
    for lag in [12, 24, 40] {
        let mut phone = Phone::new(lag);
        phone.writes("see @sr");
        press(&mut phone, Key::Down);
        press(&mut phone, Key::Down);
        phone.picks = Some("see @src/".into());
        phone.types("\n");
        (0..2 * lag + 2).for_each(|_| phone.frame());
        phone.writes("teh ");
        phone.wait();
        assert_eq!(phone.before, "see @src/teh ", "lag {lag}");
    }
}

#[test]
fn typing_straight_on_in_a_directory_picked_with_return_corrects_nothing() {
    for lag in [12, 15] {
        let mut phone = Phone::new(lag);
        phone.writes("see @sr");
        press(&mut phone, Key::Down);
        press(&mut phone, Key::Down);
        phone.picks = Some("see @src/".into());
        phone.types("\n");
        phone.writes("wiht ");
        phone.wait();
        assert_eq!(phone.before, "see @src/wiht ", "lag {lag}");
    }
}

#[test]
fn a_late_report_on_the_line_above_says_nothing_of_a_new_one() {
    for (how, new_line) in NEW_LINES {
        for pause in (60..=220).step_by(20) {
            let mut phone = Phone::new(40);
            phone.pi_has("say ", "");
            phone.ctrl('c');
            phone.ctrl('e');
            phone.writes("/mod");
            new_line(&mut phone);
            (0..pause).for_each(|_| phone.frame());
            phone.writes("teh build adn ");
            phone.wait();
            assert_eq!(phone.before, "the build and ", "{how}, pause {pause}");
        }
    }
}

#[test]
fn a_late_report_on_a_line_already_sent_says_nothing_of_the_next() {
    for command in ["/mod", "see @src"] {
        for pause in (0..120).step_by(10) {
            let mut phone = Phone::new(40);
            phone.pi_has("say ", "");
            phone.ctrl('c');
            phone.ctrl('e');
            phone.writes(command);
            phone.types("\n");
            (0..pause).for_each(|_| phone.frame());
            phone.writes("teh build adn taht ");
            phone.wait();
            let case = format!("{command}, pause {pause}");
            assert_eq!(phone.before, "the build and that ", "{case}");
        }
    }
}

#[test]
fn a_file_pi_completes_ends_at_a_space_already_typed() {
    let mut phone = Phone::new(40);
    phone.pi_has("see ", "");
    phone.types("@a");
    phone.wait();
    phone.before = "see @abc".into();
    phone.pi_says();
    phone.types(" ");
    (0..phone.lag).for_each(|_| phone.frame());
    assert_eq!(phone.text(), "", "Pi's own change has arrived");
    phone.writes("teh ");
    phone.wait();
    assert_eq!(phone.before, "see @abc the ");
}

#[test]
fn return_ends_a_command_only_pi_knew_of() {
    let mut phone = Phone::new(20);
    phone.raw = true;
    phone.pi_has("the second line of a shell command", "");
    assert_eq!(phone.traits(), RAW);
    phone.raw = false;
    phone.lag = 260;
    phone.types("\n");
    phone.writes("teh ");
    assert_eq!((phone.traits(), phone.text()), (CORRECTS, "the ".into()));
}

#[test]
fn words_typed_while_the_connection_is_replaced_are_corrected() {
    for unconfirmed in ["", "sent "] {
        let mut phone = Phone::new(20);
        phone.pi_has("say ", "");
        phone.news.clear();
        phone.types(unconfirmed);
        phone.horde.holds_attaches(true);
        phone.reconnects();
        (0..3).for_each(|_| phone.frame());
        phone.writes(SHORT);
        assert_eq!(phone.before, "say ", "Pi has none of it yet");
        phone.horde.holds_attaches(false);
        phone.wait();
        assert_eq!(
            phone.before,
            format!("say {unconfirmed}{}", corrected(SHORT))
        );
        assert_eq!(phone.text(), phone.before);
        assert!(!phone.flickered(), "{:?}", phone.news);
    }
}

#[test]
fn pis_own_change_with_nothing_on_its_way_shows_at_once() {
    let mut phone = Phone::new(20);
    phone.types("say ");
    phone.wait();
    phone.news.clear();
    phone.before = "from history ".into();
    phone.pi_says();
    let frames = phone.frames_until("from history ");
    assert!(frames <= phone.lag + 2, "{frames} frames");
    assert_eq!(phone.news.len(), 1);
}

#[test]
fn a_word_after_a_file_is_corrected_before_pi_has_the_space() {
    for lag in [1, 12, 40, 90] {
        let mut phone = Phone::new(lag);
        phone.writes("see @teh teh build adn /teh wiht it ");
        phone.wait();
        assert_eq!(phone.before, "see @teh the build and /teh with it ");
        phone.pi_has("", "");
        phone.writes("/teh teh ");
        phone.wait();
        assert_eq!(phone.before, "/teh the ");
    }
}

#[test]
fn a_command_pi_knows_of_stays_raw_through_its_spaces() {
    let mut phone = Phone::new(40);
    phone.raw = true;
    phone.pi_has("second line of a shell command ", "");
    phone.news.clear();
    phone.writes("teh teh ");
    phone.wait();
    assert_eq!(phone.traits(), RAW);
    assert!(phone.before.ends_with("teh teh "));
    assert!(!phone.flickered());
}

#[test]
fn autocorrect_stays_on_after_a_repaint_however_long_pi_says_nothing() {
    let mut phone = Phone::new(2);
    phone.pi_has("draft ", "");
    phone.lag = 1200;
    phone.repaints();
    (0..1000).for_each(|_| phone.frame());
    phone.writes("teh ");
    assert_eq!(
        (phone.traits(), phone.text()),
        (CORRECTS, "draft the ".into())
    );
    assert!(!phone.flickered());
}

#[test]
fn a_menu_that_opened_unseen_corrects_nothing_once_pi_answers() {
    for lag in [1, 20] {
        let mut phone = Phone::new(lag);
        phone.pi_has("draft ", "");
        phone.focus(OTHER);
        phone.wait();
        phone.focus = false;
        phone.repaints();
        phone.focus(PI);
        (0..2 * lag + 10).for_each(|_| phone.frame());
        assert_eq!((phone.traits(), phone.text()), (OFF, String::new()));
    }
}

/// What Pi's prompt has once every key on its way arrives.
fn arriving<H: Horde>(phone: &Rig<H>) -> Line {
    let mut line = Line {
        before: phone.before.clone(),
        after: phone.after.clone(),
        ..Line::default()
    };
    for (_, out) in &phone.up {
        let Out::Input(bytes) = out else { continue };
        if SHIFT_RETURN.iter().any(|key| bytes.starts_with(key)) {
            line.edit(Edit::Type('\n'));
        }
        match ARROWS.iter().position(|arrow| bytes.starts_with(arrow)) {
            Some(0) => line.edit(Edit::Left),
            Some(_) => line.edit(Edit::Right),
            None => {}
        }
        let keys = bytes.split(|&b| b == 0x1b).next().unwrap();
        for &key in keys {
            match key {
                0x7f => line.edit(Edit::Backspace),
                b'\r' => line.edit(Edit::Return),
                key if key.is_ascii_control() => {}
                key => line.edit(Edit::Type(key.into())),
            }
        }
    }
    line
}

/// `lines` is whether Pi says what's on the other lines, and new lines are typed.
pub fn types_at_random<H: Horde>(seed: u64, steps: usize, lines: bool) {
    let mut dice = seed;
    let mut roll = |sides: u64| {
        dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (dice >> 33) % sides
    };
    let mut phone = Rig::<H>::new([1, 5, 12, 40][seed as usize % 4]);
    phone.lines = lines;
    let lag = phone.lag;
    let (mut shown, mut frames) = (0, 0);
    // What should be there once the letters lost with a connection are typed again.
    let mut mended: Option<Line> = None;
    for step in 0..steps {
        let act = roll(60);
        let mut went = 0;
        match act {
            0 => phone.repaints(),
            1 => phone.ctrl('e'),
            24..28 if lines => phone.new_line(),
            2 => phone.types("\n"),
            3 => {
                phone.focus(OTHER);
                phone.types("ls");
                if roll(2) == 0 {
                    phone.repaints();
                }
                phone.focus(PI);
                phone.frame();
            }
            4 => phone.lag = lag * (1 + roll(4) as usize),
            5 => phone.horde.key(rune::KeyEvent {
                key: Key::Up,
                mods: Default::default(),
            }),
            6 => {
                let (before, after) = phone.sides();
                mended = Some(Line {
                    before,
                    after,
                    ..Line::default()
                });
                phone.up.clear();
                phone.reconnects();
            }
            7..15 => phone.does(Field::delete),
            15..18 => press(&mut phone, Key::Left),
            18..20 => press(&mut phone, Key::Right),
            20..24 => went = phone.moves(roll(7) as isize - 3),
            letter => phone.types(&char::from(b'a' + letter as u8 % 26).to_string()),
        }
        if let Some(line) = &mut mended {
            match act {
                24..28 if lines => line.edit(Edit::Type('\n')),
                2 => line.edit(Edit::Return),
                7..15 => line.edit(Edit::Backspace),
                15..24 => {
                    let went = match act {
                        15..18 => -1,
                        18..20 => 1,
                        _ => went,
                    };
                    let edit = if went < 0 { Edit::Left } else { Edit::Right };
                    for _ in 0..went.abs() {
                        match line.takes(edit) {
                            true => line.edit(edit),
                            false => *line = Line::default(),
                        }
                    }
                }
                letter @ 24.. => line.edit(Edit::Type((b'a' + letter as u8 % 26).into())),
                _ => {}
            }
        }
        for _ in 0..roll(9) {
            phone.frame();
            let text = phone.sides();
            frames += 1;
            shown += usize::from(!phone.text().is_empty());
            let is = |l: &Line| l.before.ends_with(&text.0) && l.after.starts_with(&text.1);
            let arriving = arriving(&phone);
            assert!(
                mended.as_ref().is_some_and(is) || is(&arriving),
                "seed {seed}, step {step}: {text:?} for {arriving:?}"
            );
        }
    }
    phone.wait();
    phone.wait();
    phone.types(" ");
    phone.wait();
    let pis = (phone.before.clone(), phone.after.clone());
    assert_eq!(phone.sides(), pis, "seed {seed}");
    assert!(
        lag > 1 || shown * 2 > frames,
        "seed {seed}: {shown} of {frames}"
    );
}

#[test]
fn the_text_shown_is_never_wrong_whatever_is_typed_dropped_or_delayed() {
    for lines in [false, true] {
        (1..=100).for_each(|seed| types_at_random::<Logic>(seed, 150, lines));
    }
}
