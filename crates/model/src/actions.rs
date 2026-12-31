use herdr_proto::methods::{MachineExec, TerminalLabel};
use herdr_shared::{Axis, Intent, Node, Size, fresh_id_on, labels, machine_of};

use crate::action::{Action, CopyAction, Direction, Edge, Popup, PopupAction, Split};
use crate::effect::{Effect, Effects, Level, Pick, QuestionCopy, Request, TerminalCommand, Toast};
use crate::folders::{self, Lookup, NewSpace};
use crate::geometry::{self, Geometry, Rect};
use crate::links;
use crate::machines::{MachineAction, MachineCall};
use crate::mode::{
    self, Confirm, Confirmed, CopyState, JumpPopup, ListPopup, Menu, Mode, PopupState, Prompt,
    Rename,
};
use crate::model::{EDITOR_LABEL, Launch, Model, NAVIGATE_TIMEOUT, Pending};
use crate::popups;
use crate::questions::{self, Target};
use crate::world::SpaceExt;

pub(crate) fn answer_unsent(why: impl Into<String>) -> Toast {
    Toast::new(Level::Error, "Your answer wasn't sent", why)
}

impl Model {
    pub(crate) fn run(&mut self, action: Action, fx: &mut Effects) {
        match action {
            Action::App(command) => fx.push(Effect::App(command)),
            Action::Open(popup) => self.open(popup, fx),
            Action::CopyMode => self.copy_mode(fx),
            Action::Review => self.review(fx),
            Action::TabNew => self.new_tab(None, fx),
            Action::NewTabIn(space) => {
                if self.world.space(&space).is_some() {
                    self.new_tab(Some(&space), fx);
                }
            }
            Action::TabMenu(tab) => {
                if let Some(space) = self.world.space_of(&tab).filter(|s| s.tab(&tab).is_some()) {
                    let menu = Menu::tab(&tab, &space.id);
                    self.open_popup(PopupState::Menu(menu), fx);
                }
            }
            Action::TabClose => {
                if let Some(tab) = self.shown_tab().map(|t| t.id.clone()) {
                    self.close_tab(&tab, fx);
                }
            }
            Action::CloseTabOf(tab) => self.close_tab(&tab, fx),
            Action::TabNext => self.step_tab(1, fx),
            Action::TabPrev => self.step_tab(-1, fx),
            Action::TabSelect(n) => {
                let tab = self.active_space().and_then(|s| {
                    let shown = self.shown_tabs(s);
                    shown
                        .get(usize::from(n).checked_sub(1)?)
                        .map(|t| t.id.clone())
                });
                if let Some(tab) = tab {
                    self.view.select_tab(&self.world, &tab);
                }
            }
            Action::ShowTab(tab) => {
                self.view.select_tab(&self.world, &tab);
            }
            Action::TabRename => {
                if let Some(tab) = self.shown_tab().map(|t| t.id.clone()) {
                    self.rename(Rename::Tab(tab), fx);
                }
            }
            Action::RenameTabOf(tab) => self.rename(Rename::Tab(tab), fx),
            Action::MoveTab { tab, to } => {
                if self.world.tab(&tab).is_some() {
                    self.edit(Intent::MoveTab { tab, to }, fx);
                }
            }
            Action::JumpBack | Action::JumpForward => {
                let world = &self.world;
                let live = |t: &str| world.tab(t).is_some();
                let to = if action == Action::JumpBack {
                    self.view.jumps.back(live)
                } else {
                    self.view.jumps.forward(live)
                };
                if let Some(tab) = to {
                    self.view.select_tab(&self.world, &tab);
                }
            }
            Action::SpaceNext | Action::SpacePrev => {
                let ids: Vec<String> = self.world.spaces().map(|s| s.id.clone()).collect();
                let active = self.active_space().map(|s| s.id.clone());
                if let Some(i) = ids.iter().position(|id| Some(id) == active.as_ref()) {
                    let n = ids.len();
                    let j = if action == Action::SpaceNext {
                        (i + 1) % n
                    } else {
                        (i + n - 1) % n
                    };
                    self.view.active = Some(ids[j].clone());
                }
            }
            Action::SpaceSelect(n) => {
                let id = usize::from(n)
                    .checked_sub(1)
                    .and_then(|i| self.world.spaces().nth(i))
                    .map(|s| s.id.clone());
                if let Some(id) = id {
                    self.view.active = Some(id);
                }
            }
            Action::SpaceRename => {
                if let Some(space) = self.active_space().map(|s| s.id.clone()) {
                    self.rename(Rename::Space(space), fx);
                }
            }
            Action::SpaceClose => {
                if let Some(space) = self.active_space().map(|s| s.id.clone()) {
                    self.ask_close_space(&space, fx);
                }
            }
            Action::AgentNext | Action::AgentPrev => {
                let by = if action == Action::AgentNext { 1 } else { -1 };
                let order = self.agent_order();
                let focused = self
                    .focused_terminal()
                    .filter(|a| self.world.is_agent(a))
                    .map(|a| self.root_agent(a));
                let at = order.iter().position(|a| Some(a) == focused.as_ref());
                if let Some(agent) = step_in(&order, at, by) {
                    self.focus_agent(&agent, fx);
                }
            }
            Action::AgentSelect(n) => {
                let rows = self.agent_rows();
                if let Some(agent) = usize::from(n).checked_sub(1).and_then(|i| rows.get(i)) {
                    let agent = agent.clone();
                    self.focus_agent(&agent, fx);
                }
            }
            Action::FocusAgent(address) => self.focus_agent(&address, fx),
            Action::OpenQuestion(key) => self.open_questions(Target::Question(key), fx),
            Action::OpenQuestionsOf(address) => self.open_questions(Target::Agent(address), fx),
            Action::FocusPane(pane) => {
                self.view.focus_pane(&self.world, &pane);
            }
            Action::PaneSplit(split) => self.split(split, fx),
            Action::PaneClose => self.close_pane(fx),
            Action::PaneZoom => {
                if let Some(pane) = self.focused_pane() {
                    self.view.toggle_zoom(&self.world, &pane);
                }
            }
            Action::PaneGo(direction) => self.go(direction),
            Action::PaneNavigate(direction) => self.navigate(direction, fx),
            Action::PaneSwap(direction) => self.swap(direction, fx),
            Action::PaneResize(direction) => self.resize(direction, fx),
            Action::ResizeSplit { sizes } => {
                let changes = sizes.iter().any(|(id, size)| {
                    self.world
                        .node(id)
                        .is_some_and(|n| !same_size(n.size(), *size))
                });
                if changes {
                    self.edit(Intent::Resize { sizes }, fx);
                }
            }
            Action::DragDivider {
                container,
                index,
                at,
            } => self.drag_divider(&container, index, at, fx),
            Action::RearrangePane { pane, target, edge } => {
                self.rearrange(&pane, &target, edge, fx)
            }
            Action::Terminal(command) => {
                if let Some(address) = self.keyboard_terminal().map(str::to_owned) {
                    fx.push(Effect::Terminal {
                        address,
                        command: TerminalCommand::Action(command),
                    });
                } else {
                    fx.handled = false;
                }
            }
            Action::Popup(popup) => self.popup(popup, fx),
            Action::AgentJumpKey(c) => self.jump_key(c, fx),
            Action::Copy(copy) => self.copy(copy, fx),
            Action::TerminalMenu(pane) => {
                if let Some(menu) = popups::terminal_menu(self, &pane) {
                    self.open_popup(PopupState::Menu(menu), fx);
                }
            }
            Action::PeekMenu => {
                if let Some(menu) = popups::peek_menu(self) {
                    self.open_popup(PopupState::Menu(menu), fx);
                }
            }
            Action::SpaceNew(machine) => self.new_space(machine, None, fx),
            Action::NewSpaceIn { machine, folder } => self.new_space(machine, folder, fx),
            Action::ShowSpace(id) => {
                let tab = self
                    .world
                    .space(&id)
                    .map(|space| popups::terminal_tab(self, space));
                match tab {
                    Some(Some(tab)) => {
                        self.view.select_tab(&self.world, &tab);
                    }
                    Some(None) => self.view.active = Some(id),
                    None => {}
                }
            }
            Action::FromPalette(action) => {
                if let Some(name) = action.name() {
                    self.view.remember_command(&name);
                }
                self.run(*action, fx);
            }
            Action::RightClicks {
                terminal,
                to_program,
            } => {
                if self.world.is_live(&terminal) {
                    let to = if to_program { "program" } else { "" };
                    let labels = [(labels::RIGHT_CLICK.to_owned(), to.to_owned())].into();
                    self.call(
                        fx,
                        Request::Label(TerminalLabel {
                            terminal,
                            labels,
                            ..Default::default()
                        }),
                        None,
                    );
                }
            }
            Action::Park(terminal) => {
                if let Some(pane) = self.world.pane_of(&terminal) {
                    self.call(
                        fx,
                        Request::Label(TerminalLabel {
                            terminal: terminal.clone(),
                            labels: labels::for_park(),
                            ..Default::default()
                        }),
                        Some(Pending::Park {
                            pane,
                            terminal,
                            labelled: false,
                        }),
                    );
                } else if self.world.terminal(&terminal).is_some() {
                    self.park(&terminal, fx);
                }
            }
            Action::EditFile(path) => self.edit_file(&path, fx),
            Action::RenamePaneOf(pane) => self.rename(Rename::Pane(pane), fx),
            Action::Machine(action) => self.machine(action, fx),
            Action::CopyText(text) => fx.push(Effect::Clipboard(text)),
            Action::Peek(address) => self.open_peek(&address, fx),
            Action::ClosePeek => self.close_peek(fx),
            Action::KeepPeek => self.keep_peeked(fx),
            Action::FoldSubagents(_) => fx.push(Effect::NotYet(action)),
            Action::OpenLink {
                address,
                link,
                click,
            } => self.open_link(&address, &link, click, fx),
        }
    }

    fn new_folder(&self) -> String {
        self.focused_terminal()
            .and_then(|a| self.world.folder_of(a))
            .map(str::to_owned)
            .or_else(|| self.active_space().map(|s| s.folder.clone()))
            .filter(|f| !f.is_empty())
            .unwrap_or_else(|| self.home.clone())
    }

    fn new_tab(&mut self, space: Option<&str>, fx: &mut Effects) {
        self.new_tab_running(space, "", Vec::new(), fx);
    }

    pub(crate) fn new_tab_running(
        &mut self,
        space: Option<&str>,
        name: &str,
        argv: Vec<String>,
        fx: &mut Effects,
    ) {
        let shown = self.active_space().map(|s| s.id.clone());
        let space = match space {
            Some(id) => self.world.space(id),
            None => self.active_space(),
        };
        let folder = match space {
            Some(s) if Some(&s.id) != shown.as_ref() => {
                match (s.folder.is_empty(), machine_of(&s.id)) {
                    (false, _) => s.folder.clone(),
                    (true, Some(_)) => String::new(),
                    (true, None) => self.home.clone(),
                }
            }
            _ => self.new_folder(),
        };
        let Some(space) = space else {
            let launch = Launch::Space {
                space: fresh_id_on("sp", None),
                name: String::new(),
                folder: folder.clone(),
                tab: fresh_id_on("tb", None),
                tab_name: name.to_owned(),
                pane: fresh_id_on("p", None),
                focus: true,
            };
            let argv = self.in_login_shell(argv, None);
            self.launch(None, &folder, launch, argv, None, fx);
            return;
        };
        let machine = machine_of(&space.id).map(str::to_owned);
        let m = machine.as_deref();
        let argv = self.in_login_shell(argv, m);
        let launch = Launch::Tab {
            space: space.id.clone(),
            tab: fresh_id_on("tb", m),
            name: name.to_owned(),
            pane: fresh_id_on("p", m),
            after: self
                .view
                .selected_tab(&self.world, space)
                .map(|t| t.id.clone()),
        };
        self.launch(machine, &folder, launch, argv, None, fx);
    }

    fn in_login_shell(&self, argv: Vec<String>, machine: Option<&str>) -> Vec<String> {
        match (argv.is_empty(), machine) {
            (true, _) => argv,
            (false, Some(_)) => crate::shell::remote(argv),
            (false, None) => crate::shell::login(&self.shell, argv),
        }
    }

    fn new_space(&mut self, machine: Option<String>, folder: Option<String>, fx: &mut Effects) {
        self.new_space_running(machine, folder, "", Vec::new(), fx);
    }

    pub(crate) fn new_space_running(
        &mut self,
        machine: Option<String>,
        folder: Option<String>,
        tab_name: &str,
        argv: Vec<String>,
        fx: &mut Effects,
    ) {
        let m = machine.as_deref();
        let folder = folder
            .filter(|f| !f.is_empty())
            .or_else(|| {
                self.focused_terminal()
                    .filter(|t| machine_of(t) == m)
                    .and_then(|t| self.world.folder_of(t))
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| {
                if m.is_some() {
                    String::new()
                } else {
                    self.home.clone()
                }
            });
        let launch = Launch::Space {
            space: fresh_id_on("sp", m),
            name: String::new(),
            folder: folder.clone(),
            tab: fresh_id_on("tb", m),
            tab_name: tab_name.to_owned(),
            pane: fresh_id_on("p", m),
            focus: true,
        };
        let argv = self.in_login_shell(argv, m);
        self.launch(machine, &folder, launch, argv, None, fx);
    }

    fn edit_file(&mut self, path: &str, fx: &mut Effects) {
        let folder = std::path::Path::new(path)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| self.home.clone());
        let argv = editor_argv(path);
        let space = self
            .active_space()
            .filter(|s| machine_of(&s.id).is_none())
            .or_else(|| self.world.spaces().find(|s| machine_of(&s.id).is_none()))
            .map(|s| s.id.clone());
        let launch = match space {
            Some(space) => {
                let after = self
                    .world
                    .space(&space)
                    .and_then(|s| self.view.selected_tab(&self.world, s))
                    .map(|t| t.id.clone());
                Launch::Tab {
                    space,
                    tab: fresh_id_on("tb", None),
                    name: String::new(),
                    pane: fresh_id_on("p", None),
                    after,
                }
            }
            None => Launch::Space {
                space: fresh_id_on("sp", None),
                name: String::new(),
                folder: folder.clone(),
                tab: fresh_id_on("tb", None),
                tab_name: String::new(),
                pane: fresh_id_on("p", None),
                focus: true,
            },
        };
        self.launch(None, &folder, launch, argv, None, fx);
    }

    fn split(&mut self, split: Split, fx: &mut Effects) {
        let Some(target) = self.focused_pane() else {
            return;
        };
        let machine = machine_of(&target).map(str::to_owned);
        let m = machine.as_deref();
        let axis = match split {
            Split::Right => Axis::Row,
            Split::Down => Axis::Column,
        };
        let folder = self.new_folder();
        let launch = Launch::Split {
            target,
            axis,
            pane: fresh_id_on("p", m),
            container: fresh_id_on("s", m),
        };
        self.launch(machine, &folder, launch, Vec::new(), None, fx);
    }

    fn open_link(&mut self, address: &str, link: &str, click: Option<u64>, fx: &mut Effects) {
        if links::is_url(link) {
            fx.push(Effect::Open(link.to_owned()));
            return;
        }
        let Some(lookup) = links::Lookup::of(link) else {
            link_refused(format!("Horde can't read the file link {link}"), fx);
            return;
        };
        let cwd = self.world.folder_of(address).unwrap_or_default().to_owned();
        let exec = herdr_proto::methods::MachineExec {
            argv: lookup.argv(&cwd),
            on: machine_of(address).map(str::to_owned),
            timeout: Some(links::LOOKUP_TIMEOUT),
            ..Default::default()
        };
        self.call(
            fx,
            Request::Exec(exec),
            Some(Pending::Link(links::Clicked {
                address: address.to_owned(),
                click,
                cwd,
                lookup,
                from_question: self.questions_showing(),
            })),
        );
    }

    pub(crate) fn link_looked_up(
        &mut self,
        clicked: links::Clicked,
        result: Result<herdr_proto::methods::ExecResult, herdr_proto::RpcError>,
        fx: &mut Effects,
    ) {
        let links::Clicked {
            address,
            click,
            cwd,
            lookup,
            from_question,
        } = clicked;
        let found = match result {
            Ok(output) if output.succeeded() => Ok(links::found(&lookup, &output.stdout_text())),
            Ok(output) if output.timed_out => Err(format!(
                "Looking for it took longer than {} s",
                links::LOOKUP_TIMEOUT
            )),
            Ok(_) => Ok(None),
            Err(error) => Err(error.message),
        };
        if let Some(click) = click {
            let send = found == Ok(None);
            fx.push(Effect::HeldClick { click, send });
        }
        let found = match found {
            Ok(found) => found,
            Err(why) => return link_refused(why, fx),
        };
        let machine = machine_of(&address).unwrap_or(self.local_name());
        match found {
            None => {
                let path = lookup.spellings.last().map_or("", String::as_str);
                let within = if cwd.is_empty() || path.starts_with(['/', '~', '$']) {
                    String::new()
                } else {
                    format!(" in {cwd}")
                };
                link_refused(format!("There's no {path}{within} on {machine}"), fx);
            }
            Some(found) if found.file && links::is_neovim_file(&found.path) => {
                let argv = links::neovim(&found.path, found.place);
                self.run_beside(&address, argv, from_question, fx);
            }
            Some(found) if self.runs_here(&address) => fx.push(Effect::Open(found.path)),
            Some(found) => link_refused(
                format!(
                    "{} is on {machine}, and isn't a kind of file Horde opens in Neovim",
                    found.path
                ),
                fx,
            ),
        }
    }

    fn run_beside(
        &mut self,
        address: &str,
        argv: Vec<String>,
        from_question: bool,
        fx: &mut Effects,
    ) {
        let machine = machine_of(address).map(str::to_owned);
        let m = machine.as_deref();
        let folder = self
            .world
            .folder_of(address)
            .map(str::to_owned)
            .unwrap_or_else(|| self.new_folder());
        let pane = self.world.pane_of(address);
        let launch = match &pane {
            Some(pane) if !self.links_open_tabs => Launch::Split {
                target: pane.clone(),
                axis: Axis::Row,
                pane: fresh_id_on("p", m),
                container: fresh_id_on("s", m),
            },
            _ => {
                let space = match &pane {
                    Some(pane) => self.world.space_of(pane).map(|s| s.id.clone()),
                    None => self.keep_space(address),
                };
                let Some(space) = space.and_then(|id| self.world.space(&id)) else {
                    let machine = m.unwrap_or(self.local_name());
                    return link_refused(format!("{machine} has no space to open it in"), fx);
                };
                let after = match &pane {
                    Some(pane) => self.world.tab_of(pane),
                    None => self.view.selected_tab(&self.world, space),
                };
                Launch::Tab {
                    space: space.id.clone(),
                    tab: fresh_id_on("tb", m),
                    name: String::new(),
                    pane: fresh_id_on("p", m),
                    after: after.map(|t| t.id.clone()),
                }
            }
        };
        if self.peek.as_deref() == Some(address) {
            if let Some(pane) = &pane {
                self.view.focus_pane(&self.world, pane);
            }
            self.peek = None;
        }
        if from_question && let Launch::Split { pane, .. } | Launch::Tab { pane, .. } = &launch {
            self.question_file = Some(pane.clone());
        }
        self.launch(machine, &folder, launch, argv, None, fx);
    }

    fn close_pane(&mut self, fx: &mut Effects) {
        let Some(pane) = self.focused_pane() else {
            return;
        };
        let Some(tab) = self.world.tab_of(&pane) else {
            return;
        };
        if tab.root.panes().len() == 1 {
            let tab = tab.id.clone();
            self.close_tab(&tab, fx);
            return;
        }
        let address = self.world.address_of(&pane).map(str::to_owned);
        if self.edit(Intent::RemovePane { pane }, fx) {
            self.kill(address.into_iter().collect(), fx);
        }
    }

    fn close_tab(&mut self, tab: &str, fx: &mut Effects) {
        let Some(space) = self.world.space_of(tab).filter(|s| s.tab(tab).is_some()) else {
            return;
        };
        if space.tabs.len() == 1 {
            let space = space.id.clone();
            self.ask_close_space(&space, fx);
            return;
        }
        let addresses = space
            .tab(tab)
            .map(|t| t.root.addresses())
            .unwrap_or_default();
        if self.edit(
            Intent::CloseTab {
                tab: tab.to_owned(),
            },
            fx,
        ) {
            self.kill(addresses, fx);
        }
    }

    fn ask_close_space(&mut self, id: &str, fx: &mut Effects) {
        let Some(space) = self.world.space(id) else {
            return;
        };
        let panes: usize = space.tabs.iter().map(|t| t.root.panes().len()).sum();
        let detail = format!(
            "{} \u{2014} {} tabs, {} terminals",
            self.world.space_name(space, &self.home),
            space.tabs.len(),
            panes
        );
        self.open_popup(
            PopupState::Confirm(Confirm {
                title: "Close space?".into(),
                detail,
                then: Confirmed::CloseSpace(id.to_owned()),
            }),
            fx,
        );
    }

    pub(crate) fn close_space(&mut self, id: &str, fx: &mut Effects) -> bool {
        let Some(space) = self.world.space(id) else {
            return false;
        };
        let addresses: Vec<String> = space.tabs.iter().flat_map(|t| t.root.addresses()).collect();
        let (name, folder) = (space.name.clone(), space.folder.clone());
        if self.edit(
            Intent::CloseSpace {
                space: id.to_owned(),
            },
            fx,
        ) {
            self.view.remember_closed(&name, &folder);
            self.kill(addresses, fx);
            return true;
        }
        false
    }

    fn step_tab(&mut self, by: isize, fx: &mut Effects) {
        let Some(space) = self.active_space() else {
            return;
        };
        let active = self
            .view
            .selected_tab(&self.world, space)
            .map(|t| t.id.clone());
        if let Some(active) = &active
            && space.tab(active).is_some_and(|t| self.is_hidden_tab(t))
        {
            let order = self.agent_order();
            let tab_of = |a: &str| {
                self.world
                    .pane_of(a)
                    .and_then(|p| self.world.tab_of(&p))
                    .map(|t| t.id.as_str())
            };
            let focused = self.focused_terminal();
            let at = order
                .iter()
                .position(|a| Some(a.as_str()) == focused && tab_of(a) == Some(active))
                .or_else(|| order.iter().position(|a| tab_of(a) == Some(active)));
            if let Some(agent) = step_in(&order, at, by) {
                self.focus_agent(&agent, fx);
            }
            return;
        }
        let tabs = &space.tabs;
        let n = tabs.len() as isize;
        let from = active
            .as_ref()
            .and_then(|a| tabs.iter().position(|t| &t.id == a))
            .map_or(if by > 0 { -1 } else { n }, |i| i as isize);
        let target = (1..=n)
            .map(|i| &tabs[(from + by * i).rem_euclid(n) as usize])
            .find(|t| !self.is_hidden_tab(t) && !self.view.settled(&t.id))
            .filter(|t| Some(&t.id) != active.as_ref())
            .map(|t| t.id.clone());
        if let Some(target) = target {
            self.view.select_tab(&self.world, &target);
        }
    }

    pub(crate) fn focus_agent(&mut self, address: &str, fx: &mut Effects) {
        match self.world.pane_of(address) {
            Some(pane) => {
                self.view.focus_pane(&self.world, &pane);
            }
            None => self.open_peek(address, fx),
        }
    }

    fn neighbor(&self, direction: Direction, history: bool) -> Option<(String, String)> {
        let tab = self.shown_tab()?;
        let from = self.view.focused_in(tab)?;
        let zoomed = self.view.zoomed_in(tab);
        let root = if history && zoomed.as_deref() == Some(from.as_str()) {
            &tab.root
        } else {
            self.view.shown_root(tab)
        };
        let blocks = geometry::blocks(root, &self.geometry);
        let from_rect = blocks.iter().find(|(id, _)| *id == from)?.1;
        let candidates = blocks
            .iter()
            .filter(|(id, _)| *id != from && tab.root.find(id).is_some_and(Node::is_pane))
            .map(|(id, r)| (id.as_str(), *r));
        let empty = Vec::new();
        let history = if history { &self.pane_history } else { &empty };
        let to = geometry::nearest(from_rect, direction, candidates, history)?;
        Some((from, to.to_owned()))
    }

    pub(crate) fn go(&mut self, direction: Direction) {
        if let Some((_, to)) = self.neighbor(direction, true) {
            self.view.focus_pane(&self.world, &to);
        }
    }

    fn navigate(&mut self, direction: Direction, fx: &mut Effects) {
        let Some(pane) = self.focused_pane() else {
            return;
        };
        let address = self.world.address_of(&pane).map(str::to_owned);
        let server = address
            .as_deref()
            .and_then(|a| self.world.terminal(a))
            .and_then(|t| t.label(EDITOR_LABEL))
            .filter(|v| !v.is_empty())
            .map(str::to_owned);
        let (Some(address), Some(server)) = (address, server) else {
            self.go(direction);
            return;
        };
        let key = match direction {
            Direction::Left => 'h',
            Direction::Down => 'j',
            Direction::Up => 'k',
            Direction::Right => 'l',
        };
        let exec = MachineExec {
            argv: vec![
                "nvim".into(),
                "--server".into(),
                server,
                "--remote-send".into(),
                format!("<C-{key}>"),
            ],
            on: machine_of(&address).map(str::to_owned),
            timeout: Some(NAVIGATE_TIMEOUT),
            ..Default::default()
        };
        let tab = self.shown_tab().map(|t| t.id.clone());
        self.call(
            fx,
            Request::Exec(exec),
            Some(Pending::Navigate {
                address,
                pane,
                tab,
                direction,
            }),
        );
    }

    fn resize(&mut self, direction: Direction, fx: &mut Effects) {
        let Some(tab) = self.shown_tab() else {
            return;
        };
        let Some(pane) = self.view.focused_in(tab) else {
            return;
        };
        if self.view.zoomed_in(tab).is_some() {
            return;
        }
        let Some((container, index)) = geometry::resize_divider(&tab.root, &pane, direction) else {
            return;
        };
        let Some(before) = tab
            .root
            .find(&container)
            .and_then(|c| c.children().iter().filter(|c| !c.hidden()).nth(index))
            .map(|n| n.id.clone())
        else {
            return;
        };
        let rects = geometry::nodes(&tab.root, &self.geometry);
        let Some(rect) = rects.iter().find(|(id, _)| *id == before).map(|(_, r)| *r) else {
            return;
        };
        let axis = match direction {
            Direction::Left | Direction::Right => Axis::Row,
            Direction::Up | Direction::Down => Axis::Column,
        };
        let step = geometry::resize_step(&self.geometry, axis);
        let at = match direction {
            Direction::Left => rect.right() - step,
            Direction::Right => rect.right() + step,
            Direction::Up => rect.bottom() - step,
            Direction::Down => rect.bottom() + step,
        };
        self.drag_divider(&container, index, at, fx);
    }

    fn drag_divider(&mut self, container: &str, index: usize, at: f32, fx: &mut Effects) {
        let Some(tab) = self.shown_tab() else {
            return;
        };
        if self.view.zoomed_in(tab).is_some() {
            return;
        }
        let Some(sizes) = geometry::drag_sizes(&tab.root, container, index, at, &self.geometry)
        else {
            return;
        };
        let unchanged = sizes
            .iter()
            .all(|(id, size)| same_size(tab.root.find(id).and_then(Node::size), *size));
        if !unchanged {
            self.edit(Intent::Resize { sizes }, fx);
        }
    }

    pub fn pane_movable(&self, pane: &str) -> bool {
        let Some(tab) = self.shown_tab() else {
            return false;
        };
        self.view.zoomed_in(tab).is_none()
            && tab.root.panes().len() > 1
            && tab.root.find(pane).is_some_and(Node::is_pane)
            && tab.root.movable_at(pane)
    }

    fn rearrange(&mut self, pane: &str, target: &str, edge: Edge, fx: &mut Effects) {
        if pane == target || !self.pane_movable(pane) {
            return;
        }
        let Some(tab) = self
            .shown_tab()
            .filter(|t| t.root.find(target).is_some_and(Node::is_pane))
            .map(|t| t.id.clone())
        else {
            return;
        };
        let machine = machine_of(pane);
        let Some(doc) = self.world.machine(machine).and_then(|m| m.shown()) else {
            return;
        };
        let intent = match edge.side() {
            None => Intent::swap_panes(doc, pane, target),
            Some(side) => Intent::move_pane(doc, pane, target, side, fresh_id_on("s", machine)),
        };
        if let Some(intent) = intent
            && self.edit(intent, fx)
        {
            self.view.focus(&tab, pane);
        }
    }

    pub fn dividers(&self) -> Vec<geometry::Divider> {
        self.dividers_in(&self.geometry)
    }

    pub fn dividers_in(&self, geometry: &Geometry) -> Vec<geometry::Divider> {
        self.shown_tab()
            .map(|tab| geometry::dividers(self.view.shown_root(tab), geometry))
            .unwrap_or_default()
    }

    pub fn gaps(&self) -> Vec<Rect> {
        self.gaps_in(&self.geometry)
    }

    pub fn gaps_in(&self, geometry: &Geometry) -> Vec<Rect> {
        self.shown_tab()
            .map(|tab| geometry::gaps(self.view.shown_root(tab), geometry))
            .unwrap_or_default()
    }

    fn swap(&mut self, direction: Direction, fx: &mut Effects) {
        let Some((from, to)) = self.neighbor(direction, false) else {
            return;
        };
        let intent = self
            .world
            .machine(machine_of(&from))
            .and_then(|m| m.shown())
            .and_then(|doc| Intent::swap_panes(doc, &from, &to));
        if let Some(intent) = intent {
            self.edit(intent, fx);
        }
    }

    pub(crate) fn open_popup(&mut self, state: PopupState, fx: &mut Effects) {
        self.close_mode(fx);
        self.mode = Mode::Popup(state);
    }

    fn open(&mut self, popup: Popup, fx: &mut Effects) {
        let already = self.mode.popup().and_then(PopupState::popup) == Some(popup);
        self.close_mode(fx);
        if already {
            return;
        }
        if popup == Popup::Questions {
            self.open_questions(Target::Oldest, fx);
            return;
        }
        let state = match popup {
            Popup::AgentJump => PopupState::Jump(JumpPopup::default()),
            Popup::SpacePicker => {
                let mut list = ListPopup::new(popup);
                let ids: Vec<String> = self.world.spaces().map(|s| s.id.clone()).collect();
                list.set_rows(ids.len());
                let active = self.active_space().map(|s| s.id.clone());
                list.cursor = ids
                    .iter()
                    .position(|id| Some(id) == active.as_ref())
                    .unwrap_or(0);
                PopupState::List(list)
            }
            Popup::NewSpace => {
                self.look_for_folders(fx);
                PopupState::List(ListPopup::new(popup))
            }
            Popup::ReviewOn => {
                let rows = crate::review::machine_rows(self);
                let mut list = ListPopup::new(popup);
                list.set_rows(rows.len());
                list.cursor = crate::review::machine_cursor(&rows);
                PopupState::List(list)
            }
            _ => PopupState::List(ListPopup::new(popup)),
        };
        self.open_popup(state, fx);
    }

    pub(crate) fn questions_showing(&self) -> bool {
        self.mode.popup().and_then(PopupState::popup) == Some(Popup::Questions)
    }

    fn open_questions(&mut self, target: Target, fx: &mut Effects) {
        if self.questions_showing() {
            self.questions.select(&target);
            if let Mode::Popup(PopupState::List(list)) = &mut self.mode {
                list.copy = None;
            }
            return;
        }
        self.question_behind = None;
        self.peeked_from = None;
        let lookups = self.questions.open_on(&target);
        self.open_popup(PopupState::List(ListPopup::new(Popup::Questions)), fx);
        self.look_up_questions(lookups, fx);
    }

    pub(crate) fn show_question_file(&mut self, pane: &str, fx: &mut Effects) {
        if self.question_file.take_if(|file| file == pane).is_none() {
            return;
        }
        self.view.focus_pane(&self.world, pane);
        self.peek = None;
        fx.push(Effect::QuestionFileShown);
        if !self.questions_showing() {
            return;
        }
        self.question_behind = self.questions.shown().map(|asking| questions::Behind {
            key: asking.key.clone(),
            address: asking.address.clone(),
            file: pane.to_owned(),
            on_file: true,
        });
        self.close_mode(fx);
    }

    pub(crate) fn reopen_question(&mut self, key: questions::Key, fx: &mut Effects) {
        if self.questions.held().is_some_and(|h| h.asking.key == key) {
            self.question_behind = None;
            self.open_popup(PopupState::List(ListPopup::new(Popup::Questions)), fx);
            let lookups = self.questions.lookups();
            self.look_up_questions(lookups, fx);
        } else if self.questions.open().iter().any(|a| a.key == key) {
            self.open_questions(Target::Question(key), fx);
        }
    }

    pub(crate) fn return_to_question(&mut self, fx: &mut Effects) {
        let focused = self.focused_pane();
        let Some(behind) = &mut self.question_behind else {
            return;
        };
        let closed = self.world.node(&behind.file).is_none() && self.world.loaded_for(&behind.file);
        if !closed {
            behind.on_file = focused.as_deref() == Some(behind.file.as_str());
        }
        let done = closed && behind.on_file;
        let key = behind.key.clone();
        let asker = behind.address.clone();
        if self.mode != Mode::Normal || !(done || self.keyboard_terminal() == Some(asker.as_str()))
        {
            return;
        }
        self.question_behind = None;
        self.reopen_question(key, fx);
    }

    pub(crate) fn look_up_questions(&mut self, lookups: Vec<questions::Lookup>, fx: &mut Effects) {
        for lookup in lookups {
            self.call(
                fx,
                Request::Exec(lookup.exec(None)),
                Some(Pending::Questions(lookup)),
            );
        }
    }

    fn questions_key(&mut self, action: PopupAction, fx: &mut Effects) {
        match action {
            PopupAction::Close => {
                self.questions.close();
                self.mode = Mode::Normal;
            }
            PopupAction::Down => self.questions.step(1),
            PopupAction::Up => self.questions.step(-1),
            PopupAction::ScrollDown => fx.push(Effect::ScrollHalf { down: true }),
            PopupAction::ScrollUp => fx.push(Effect::ScrollHalf { down: false }),
            PopupAction::Query(text) => self.questions.edit(text),
            PopupAction::Clear => {
                if self.questions.clear() {
                    fx.push(Effect::ClearAnswer);
                }
            }
            PopupAction::Choose => {
                let Some((key, answer)) = self.questions.send() else {
                    return;
                };
                let lookup = questions::Lookup::Answer(key);
                self.call(
                    fx,
                    Request::Exec(lookup.exec(Some(&answer))),
                    Some(Pending::Questions(lookup)),
                );
                if self.questions.is_empty() {
                    self.mode = Mode::Normal;
                }
            }
            PopupAction::Toggle
            | PopupAction::CloseItem
            | PopupAction::PageUp
            | PopupAction::PageDown => {}
        }
    }

    pub(crate) fn questions_answered(
        &mut self,
        lookup: questions::Lookup,
        result: &Result<herdr_proto::methods::ExecResult, herdr_proto::RpcError>,
        fx: &mut Effects,
    ) {
        match lookup {
            questions::Lookup::List(machine) => {
                self.questions.listed_on(&machine, result);
                if self.questions_showing() {
                    let lookups = self.questions.lookups();
                    self.look_up_questions(lookups, fx);
                }
            }
            questions::Lookup::Get(key) => {
                self.questions.got(&key, result);
                self.close_answered_questions();
            }
            questions::Lookup::Answer(key) => {
                if let Some(why) = self.questions.answered(&key, result) {
                    fx.push(Effect::Toast(answer_unsent(why)));
                }
            }
        }
    }

    pub(crate) fn close_answered_questions(&mut self) {
        if self.questions_showing() && self.questions.is_empty() {
            self.mode = Mode::Normal;
        }
    }

    fn look_for_folders(&mut self, fx: &mut Effects) {
        self.openings += 1;
        let opening = self.openings;
        let machine = self
            .active_space()
            .and_then(|s| machine_of(&s.id))
            .map(str::to_owned);
        let focused = self
            .focused_terminal()
            .and_then(|t| self.world.folder_of(t))
            .map(str::to_owned);
        let mut waiting = vec![Lookup::Zoxide, Lookup::Repos];
        if machine.is_some() {
            waiting.insert(0, Lookup::Home);
        }
        let home = machine.is_none().then(|| self.home.clone());
        for &lookup in &waiting {
            let exec = MachineExec {
                argv: lookup.argv(),
                on: machine.clone(),
                timeout: Some(folders::LOOKUP_TIMEOUT),
                ..Default::default()
            };
            self.call(
                fx,
                Request::Exec(exec),
                Some(Pending::Folders { opening, lookup }),
            );
        }
        self.new_space = Some(NewSpace {
            opening,
            machine,
            focused,
            home,
            zoxide: None,
            repos: None,
            waiting,
        });
    }

    fn rename(&mut self, rename: Rename, fx: &mut Effects) {
        if let Mode::Popup(PopupState::Prompt(_)) = self.mode {
            self.mode = Mode::Normal;
            return;
        }
        let value = match &rename {
            Rename::Tab(id) => self.world.tab(id).map(|t| t.name.clone()),
            Rename::Space(id) => self.world.space(id).map(|s| s.name.clone()),
            Rename::Pane(id) => self
                .world
                .tab_of(id)
                .and_then(|t| t.root.find(id))
                .filter(|n| n.is_pane())
                .map(|n| n.title().unwrap_or_default().to_owned()),
            Rename::Machine(name) => self.world.machine(Some(name)).and(Some(name.clone())),
            Rename::Address { machine, .. } => self
                .world
                .machine(Some(machine))
                .and_then(|m| m.status.as_ref())
                .map(|v| v.machine.target.clone()),
        };
        if let Some(value) = value {
            self.open_popup(PopupState::Prompt(Prompt { rename, value }), fx);
        }
    }

    fn popup(&mut self, action: PopupAction, fx: &mut Effects) {
        if self.questions_showing() {
            self.questions_key(action, fx);
            return;
        }
        let Mode::Popup(state) = &mut self.mode else {
            return;
        };
        match (state, action) {
            (_, PopupAction::Close) => self.mode = Mode::Normal,
            (PopupState::List(list), PopupAction::Up) => list.step(-1),
            (PopupState::List(list), PopupAction::Down) => list.step(1),
            (PopupState::List(list), PopupAction::PageUp) => list.step(-mode::PAGE),
            (PopupState::List(list), PopupAction::PageDown) => list.step(mode::PAGE),
            (PopupState::Picture, PopupAction::Up) => self.step_pictures(-1, fx),
            (PopupState::Picture, PopupAction::Down) => self.step_pictures(1, fx),
            (PopupState::Menu(menu), PopupAction::Up) => menu.step(-1),
            (PopupState::Menu(menu), PopupAction::Down) => menu.step(1),
            (PopupState::Menu(menu), PopupAction::Choose) => {
                let actions = menu
                    .items
                    .get(menu.cursor)
                    .map(|item| item.actions.clone())
                    .unwrap_or_default();
                self.mode = Mode::Normal;
                for action in actions {
                    self.run(action, fx);
                }
            }
            (PopupState::List(list), PopupAction::Query(query)) => {
                list.query = query;
                list.cursor = 0;
            }
            (PopupState::List(list), PopupAction::Choose) if list.popup == Popup::ReviewOn => {
                let cursor = list.cursor;
                self.mode = Mode::Normal;
                let machine = crate::review::machine_rows(self)
                    .into_iter()
                    .nth(cursor)
                    .map(|r| r.machine);
                if let Some(machine) = machine {
                    self.review_on(machine, fx);
                }
            }
            (PopupState::List(list), PopupAction::Choose)
                if list.popup == Popup::NewSpace
                    && self
                        .new_space
                        .as_ref()
                        .is_some_and(|ns| ns.loading() && ns.rows(&list.query).is_empty()) => {}
            (
                PopupState::List(list),
                pick @ (PopupAction::Choose | PopupAction::Toggle | PopupAction::CloseItem),
            ) => {
                let how = match pick {
                    PopupAction::Choose => Pick::Choose,
                    PopupAction::Toggle => Pick::Toggle,
                    _ => Pick::CloseItem,
                };
                fx.push(Effect::Pick {
                    popup: list.popup,
                    how,
                    cursor: list.cursor,
                    query: list.query.clone(),
                });
                if how == Pick::Choose && list.popup != Popup::MachineAdd {
                    self.mode = Mode::Normal;
                }
            }
            (PopupState::Prompt(prompt), PopupAction::Query(value)) => prompt.value = value,
            (PopupState::Prompt(prompt), PopupAction::Choose) => {
                let name = prompt.value.trim().to_owned();
                let intent = match prompt.rename.clone() {
                    Rename::Tab(tab) => Intent::RenameTab { tab, name },
                    Rename::Space(space) => Intent::RenameSpace { space, name },
                    Rename::Pane(pane) => Intent::RenamePane { pane, name },
                    Rename::Machine(machine) => {
                        self.mode = Mode::Normal;
                        if !name.is_empty() && name != machine {
                            fx.push(Effect::Machine(MachineCall::Rename { machine, to: name }));
                        }
                        return;
                    }
                    Rename::Address { machine, .. } => {
                        self.mode = Mode::Normal;
                        self.start_move(&machine, &name, fx);
                        if self.moving(&machine) {
                            self.open(Popup::Machines, fx);
                        }
                        return;
                    }
                };
                self.mode = Mode::Normal;
                self.edit(intent, fx);
            }
            (PopupState::Confirm(confirm), PopupAction::Choose) => {
                let then = confirm.then.clone();
                self.mode = Mode::Normal;
                match then {
                    Confirmed::CloseSpace(space) => {
                        self.close_space(&space, fx);
                    }
                    Confirmed::RemoveMachine(machine) if self.stuck(&machine) => {
                        self.drop_move(&machine, fx);
                    }
                    Confirmed::RemoveMachine(machine) => {
                        fx.push(Effect::Machine(MachineCall::Remove(machine)))
                    }
                }
            }
            _ => {}
        }
    }

    fn machine(&mut self, action: MachineAction, fx: &mut Effects) {
        match action {
            MachineAction::Menu(name) => {
                let Some(view) = self
                    .world
                    .machine(Some(&name))
                    .and_then(|m| m.status.clone())
                else {
                    return;
                };
                let menu = if self.stuck(&name) {
                    crate::machines::stuck_menu(name)
                } else {
                    crate::machines::machine_menu(&view)
                };
                self.open_popup(PopupState::Menu(menu), fx);
            }
            MachineAction::Connect(name) => fx.push(Effect::Machine(MachineCall::Connect(name))),
            MachineAction::Add(target) => {
                let target = target.trim();
                if !target.is_empty() {
                    fx.push(Effect::Machine(MachineCall::Add(target.to_owned())));
                }
            }
            MachineAction::Rename(name) => {
                self.close_mode(fx);
                self.rename(Rename::Machine(name), fx);
            }
            MachineAction::Address(name) => {
                let Some(via) = self
                    .world
                    .machine(Some(&name))
                    .and_then(|m| m.status.as_ref())
                    .map(|v| v.machine.via)
                else {
                    return;
                };
                self.close_mode(fx);
                self.rename(Rename::Address { machine: name, via }, fx);
            }
            MachineAction::Remove(name) => {
                if self.world.machine(Some(&name)).is_none() {
                    return;
                }
                self.open_popup(
                    PopupState::Confirm(Confirm {
                        title: "Remove machine?".into(),
                        detail: format!("{name}: its terminals keep running there."),
                        then: Confirmed::RemoveMachine(name),
                    }),
                    fx,
                );
            }
        }
    }

    fn jump_key(&mut self, c: char, fx: &mut Effects) {
        let Mode::Popup(PopupState::Jump(jump)) = &self.mode else {
            return;
        };
        let typed = format!("{}{c}", jump.typed);
        let rows = self.agent_rows();
        let labels = mode::jump_labels(rows.len());
        if let Some(i) = labels.iter().position(|l| *l == typed) {
            self.mode = Mode::Normal;
            let agent = rows[i].clone();
            self.focus_agent(&agent, fx);
            return;
        }
        let waits = labels.iter().any(|l| l.starts_with(&typed));
        if let Mode::Popup(PopupState::Jump(jump)) = &mut self.mode {
            jump.typed = if waits { typed } else { String::new() };
        }
    }

    fn copy_mode(&mut self, fx: &mut Effects) {
        if self.questions_showing() {
            if self.questions.shown().is_some()
                && let Mode::Popup(PopupState::List(list)) = &mut self.mode
            {
                list.keys.clear();
                list.copy = Some(copy_mode::Vim::default());
                fx.push(Effect::QuestionCopy(QuestionCopy::Start));
            }
            return;
        }
        let Some(address) = self.keyboard_terminal().map(str::to_owned) else {
            fx.push(Effect::Toast(Toast::new(
                Level::Warning,
                "Copy mode",
                "No focused terminal",
            )));
            return;
        };
        self.close_mode(fx);
        fx.push(Effect::Terminal {
            address: address.clone(),
            command: TerminalCommand::CopyStart,
        });
        self.mode = Mode::Copy(CopyState::new(address));
    }

    fn copy(&mut self, action: CopyAction, fx: &mut Effects) {
        for &key in mode::copy_keys(action) {
            if self.mode.copy_vim().is_none() {
                break;
            }
            self.copy_key(key, fx);
        }
    }

    pub(crate) fn copy_key(&mut self, key: copy_mode::Key, fx: &mut Effects) -> bool {
        if let Mode::Popup(PopupState::List(list)) = &mut self.mode {
            let Some(vim) = list.copy.as_mut() else {
                return false;
            };
            let step = vim.key(key);
            for command in step.commands {
                fx.push(Effect::QuestionCopy(QuestionCopy::Run(command)));
            }
            if step.leave {
                list.copy = None;
            }
            return step.taken;
        }
        let Mode::Copy(copy) = &mut self.mode else {
            return false;
        };
        let step = copy.vim.key(key);
        for command in step.commands {
            fx.push(Effect::Terminal {
                address: copy.address.clone(),
                command: TerminalCommand::Copy(command),
            });
        }
        if step.leave {
            self.close_mode(fx);
        }
        step.taken
    }
}

fn same_size(now: Option<Size>, size: Size) -> bool {
    now == Some(size) || (now.is_none() && size == Size::Weight(1.0))
}

fn link_refused(why: String, fx: &mut Effects) {
    fx.push(Effect::Toast(Toast::new(
        Level::Error,
        "Couldn't open the link",
        why,
    )));
}

pub(crate) fn editor_argv(path: &str) -> Vec<String> {
    ["/bin/sh", "-c", "exec ${EDITOR:-nvim} \"$1\"", "sh", path]
        .into_iter()
        .map(str::to_owned)
        .collect()
}

fn step_in(order: &[String], at: Option<usize>, by: isize) -> Option<String> {
    if order.is_empty() {
        return None;
    }
    let Some(at) = at else {
        return Some(if by > 0 {
            order[0].clone()
        } else {
            order[order.len() - 1].clone()
        });
    };
    if order.len() < 2 {
        return None;
    }
    let n = order.len() as isize;
    Some(order[(at as isize + by).rem_euclid(n) as usize].clone())
}

#[cfg(test)]
mod tests {
    use super::step_in;

    fn order(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn stepping_wraps_and_starts_from_outside_at_the_ends() {
        let o = order(&["a", "b", "c"]);
        assert_eq!(step_in(&o, Some(0), 1).as_deref(), Some("b"));
        assert_eq!(step_in(&o, Some(2), 1).as_deref(), Some("a"));
        assert_eq!(step_in(&o, Some(0), -1).as_deref(), Some("c"));
        assert_eq!(step_in(&o, None, 1).as_deref(), Some("a"));
        assert_eq!(step_in(&o, None, -1).as_deref(), Some("c"));
        assert_eq!(step_in(&order(&["a"]), Some(0), 1), None);
        assert_eq!(step_in(&order(&["a"]), None, 1).as_deref(), Some("a"));
        assert_eq!(step_in(&[], None, 1), None);
    }
}
