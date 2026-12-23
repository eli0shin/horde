use model::PopupAction;
use model::mode::{Confirm, Prompt, Rename};
use rune::{El, col, row, text};

use crate::State;
use crate::view::overlay::{self, Place};

pub const PLACE: Place = Place::Dialog {
    width: 380.0,
    height: None,
};

pub fn words(prompt: &Prompt) -> (&'static str, &'static str) {
    match prompt.rename {
        Rename::Tab(_) => ("Rename tab", "empty: its number"),
        Rename::Space(_) => ("Rename space", "empty: named after its folder"),
        Rename::Pane(_) => ("Rename pane", "empty: unnamed"),
        Rename::Machine(_) => (
            "Rename machine",
            "addresses using the old name stop working",
        ),
        Rename::Address { via: false, .. } => (
            "Edit address",
            "like vps, can@10.0.0.7:2222 or ssh://can@host:2222",
        ),
        Rename::Address { via: true, .. } => ("Edit address", "the command that reaches it"),
    }
}

fn buttons(s: &State, yes: &str) -> El {
    row()
        .w_full()
        .pt(20.0)
        .gap(8.0)
        .justify_end()
        .child(overlay::button(
            s,
            "dialog-cancel",
            "Cancel",
            false,
            PopupAction::Close,
        ))
        .child(overlay::button(
            s,
            "dialog-yes",
            yes,
            true,
            PopupAction::Choose,
        ))
}

pub fn prompt(s: &State, prompt: &Prompt) -> El {
    let (title, hint) = words(prompt);
    let what = match prompt.rename {
        Rename::Address { via: false, .. } => "Address",
        Rename::Address { via: true, .. } => "Command",
        _ => "Name",
    };
    col()
        .w_full()
        .padding(18.0)
        .child(overlay::title(
            s,
            "prompt-title",
            title,
            Some(overlay::note(s, "Esc")),
        ))
        .child(
            text(what)
                .font(s.ui_font(11.5, 400.0))
                .color(s.chrome.dim)
                .pt(16.0)
                .pb(7.0),
        )
        .child(overlay::field(s, what, None, None))
        .child(
            overlay::note(s, hint)
                .key("prompt-hint")
                .font(s.ui_font(11.5, 400.0))
                .pt(6.0),
        )
        .child(buttons(s, "Save"))
}

pub fn confirm(s: &State, confirm: &Confirm) -> El {
    col()
        .w_full()
        .padding(18.0)
        .gap(12.0)
        .child(overlay::title(
            s,
            "confirm-title",
            &confirm.title,
            Some(overlay::note(s, "Esc")),
        ))
        .child(
            text(confirm.detail.clone())
                .key("confirm-detail")
                .font(s.ui_font(13.0, 400.0))
                .color(s.chrome.muted)
                .w_full(),
        )
        .child(buttons(s, "Confirm").pt(8.0))
}
