use herdr_frontend_mobile::keys::{Raw, flags};

const META_SHIFT: i32 = 0x1;
const META_ALT: i32 = 0x2;
const META_CTRL: i32 = 0x1000;
const META_META: i32 = 0x1_0000;

pub fn raw(key_code: i32, meta: i32, typed: i32, unmodified: i32) -> Raw {
    let mut held = 0;
    for (android, flag) in [
        (META_SHIFT, flags::SHIFT),
        (META_ALT, flags::ALTERNATE),
        (META_CTRL, flags::CONTROL),
        (META_META, flags::COMMAND),
    ] {
        if meta & android != 0 {
            held |= flag;
        }
    }
    Raw {
        usage: usage(key_code),
        characters: character(typed),
        unmodified: character(unmodified),
        flags: held,
    }
}

fn character(code: i32) -> String {
    u32::try_from(code)
        .ok()
        .filter(|c| *c != 0)
        .and_then(char::from_u32)
        .map(String::from)
        .unwrap_or_default()
}

fn usage(key_code: i32) -> u32 {
    let code = key_code as u32;
    match key_code {
        29..=54 => 0x04 + (code - 29),
        7 => 0x27,
        8..=16 => 0x1E + (code - 8),
        66 => 0x28,
        111 => 0x29,
        67 => 0x2A,
        61 => 0x2B,
        62 => 0x2C,
        69 => 0x2D,
        70 => 0x2E,
        71 => 0x2F,
        72 => 0x30,
        73 => 0x31,
        74 => 0x33,
        75 => 0x34,
        68 => 0x35,
        55 => 0x36,
        56 => 0x37,
        76 => 0x38,
        115 => 0x39,
        131..=142 => 0x3A + (code - 131),
        124 => 0x49,
        122 => 0x4A,
        92 => 0x4B,
        112 => 0x4C,
        123 => 0x4D,
        93 => 0x4E,
        22 => 0x4F,
        21 => 0x50,
        20 => 0x51,
        19 => 0x52,
        160 => 0x58,
        113 => 0xE0,
        59 => 0xE1,
        57 => 0xE2,
        117 => 0xE3,
        114 => 0xE4,
        60 => 0xE5,
        58 => 0xE6,
        118 => 0xE7,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use herdr_frontend_mobile::keys::{Press, press};

    use super::*;

    fn pressed(key_code: i32, meta: i32, typed: char, unmodified: char) -> String {
        match press(&raw(key_code, meta, typed as i32, unmodified as i32)) {
            Some(Press::Key {
                event,
                physical,
                base,
            }) => {
                let m = event.mods;
                format!(
                    "{:?} {physical:?} {base:?} shift {} ctrl {} alt {} cmd {}",
                    event.key, m.shift, m.ctrl, m.alt, m.cmd
                )
            }
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn letters_digits_and_symbols_are_the_keys_they_sit_on() {
        assert_eq!(
            pressed(29, 0, 'a', 'a'),
            "Text(\"a\") KeyA Some('a') shift false ctrl false alt false cmd false"
        );
        assert_eq!(
            pressed(7, 0, '0', '0'),
            "Text(\"0\") Digit0 Some('0') shift false ctrl false alt false cmd false"
        );
        assert_eq!(
            pressed(11, META_SHIFT, '$', '4'),
            "Text(\"$\") Digit4 Some('4') shift true ctrl false alt false cmd false"
        );
    }

    #[test]
    fn a_ctrl_or_meta_chord_that_types_nothing_is_the_keys_own_character() {
        assert_eq!(
            pressed(30, META_CTRL, '\0', 'b'),
            "Text(\"b\") KeyB Some('b') shift false ctrl true alt false cmd false"
        );
        assert_eq!(
            pressed(48, META_META, '\0', 't'),
            "Command('t') KeyT Some('t') shift false ctrl false alt false cmd true"
        );
    }

    #[test]
    fn named_keys_and_modifiers_have_no_character() {
        for (code, key) in [
            (66, "Enter"),
            (111, "Escape"),
            (67, "Backspace"),
            (61, "Tab"),
            (19, "Up"),
            (22, "Right"),
            (112, "Delete"),
            (123, "End"),
            (131, "Function(1)"),
        ] {
            assert!(pressed(code, 0, '\0', '\0').starts_with(key), "{code}");
        }
        assert!(matches!(
            press(&raw(113, META_CTRL, 0, 0)),
            Some(Press::Modifiers(m)) if m.ctrl
        ));
    }

    #[test]
    fn back_and_a_dead_key_are_nothing_to_the_terminal() {
        assert_eq!(press(&raw(4, 0, 0, 0)), None);
        assert_eq!(character(0x8000_00B4_u32 as i32), "");
    }
}
