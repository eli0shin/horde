#[cfg(not(no_drawn_frames))]
#[path = "../frames/mod.rs"]
mod frames;

#[path = "../../../model/tests/support/mod.rs"]
mod fake_core;
#[path = "../../../herdr-client/tests/support/mod.rs"]
mod support;
#[path = "../window/mod.rs"]
mod window;

mod agent_jump;
mod attention;
mod control;
mod copy_mode;
mod desktop_chat;
mod glyph_placement;
mod harness_probes;
mod hello_window;
mod horde_open;
mod input;
mod install_script;
mod install_script_linux;
mod isolated_core;
mod keymap;
mod latency_harness;
mod logout;
mod look;
mod machines;
mod migrate;
mod mobile_chat;
mod mobile_input;
mod mobile_pictures;
mod mobile_questions;
mod mobile_selection;
mod mobile_toasts;
mod multi_viewer;
mod no_animations;
mod nothing_connected;
mod on_screen;
mod open_links;
mod panes;
mod peek;
mod pictures;
mod popups;
mod question_links;
mod questions;
mod reconnecting;
mod recovery;
mod remote_machine;
mod resize_redraw;
mod resizes;
mod scrollback;
mod selected_card;
mod send_files;
mod shell;
mod sidebar;
mod snap;
mod spinners;
mod switching;
mod tab_area;
mod tabs;
mod terminal_view;
mod tool_calls;
mod top_bar;
mod tree_lines;
mod two_viewers;
mod updates;
mod version;
mod watchdog;
mod which_key;
mod window_control;
