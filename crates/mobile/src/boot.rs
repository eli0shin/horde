use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use herdr_client::ssh::{Identity, Target};
use herdr_client::{SupervisorOptions, Transport};
use herdr_frontend::State;
use herdr_frontend::config::fonts::files;
use herdr_frontend::home::Home;
use herdr_frontend::link::{Link, Live, Offline};
use herdr_frontend::mobile::{AppKey, Device, Machine, Machines, Mobile, machines};
use rune::AppSpec;

use crate::log::{self, Log};

const KEY_FILE: &str = "ssh/id_ed25519";

pub fn home(base: &Path) -> Home {
    let home = Home::split(base.join("config"), base.join("state"));
    let _ = std::fs::create_dir_all(home.config());
    let _ = std::fs::create_dir_all(home.state());
    home
}

pub fn fonts(home: &Home) -> PathBuf {
    home.config().join("fonts")
}

pub fn identity(home: &Home, device_name: &str) -> Identity {
    let path = home.state().join(KEY_FILE);
    if let Some(identity) = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| Identity::from_openssh(&text).ok())
    {
        return identity;
    }
    let identity = Identity::generate(&format!("Horde on {device_name}"))
        .expect("the system has a random source");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = write_private(&path, &identity.to_openssh()) {
        eprintln!("horde: can't save the SSH key: {e}");
    }
    identity
}

fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(text.as_bytes())
}

fn seed_settings(home: &Home, device: Device) {
    let path = home.config().join(herdr_frontend::config::SETTINGS);
    if path.exists() {
        return;
    }
    let size = match device {
        Device::Pad => 13.0,
        Device::Phone => 12.5,
    };
    let settings = serde_json::json!({
        "font": files::DEFAULT_NAME,
        "font_size": size,
        "zoom": 1.0,
    });
    let _ = std::fs::write(
        &path,
        serde_json::to_string_pretty(&settings).unwrap_or_default(),
    );
}

pub struct Connection {
    pub machine: Machine,
    pub host_key: Arc<Mutex<Option<String>>>,
    target: Target,
    log: Log,
}

impl Connection {
    pub fn link(&self) -> Box<dyn Link> {
        let mut options = SupervisorOptions::new(Transport::Ssh(self.target.clone()));
        options.observer = self.log.observer(&self.machine);
        Box::new(Live::with_options(options))
    }
}

pub struct Boot {
    pub home: Home,
    pub identity: Identity,
    pub device: Device,
    pub log: Log,
}

impl Boot {
    pub fn new(base: &Path, device: Device, device_name: &str, system: &str) -> Boot {
        let home = home(base);
        let log = Log::open(log::folder(home.state()), device_name, system);
        log.opened();
        seed_settings(&home, device);
        herdr_frontend::mobile::fix_default_keys(home.config());
        files::add_folder(fonts(&home));
        let identity = identity(&home, device_name);
        Boot {
            home,
            identity,
            device,
            log,
        }
    }

    pub fn state(
        &self,
        machine: Option<Machine>,
        mobile: Option<Mobile>,
    ) -> (AppSpec<State>, State, Option<Connection>) {
        let mobile = mobile.unwrap_or_else(|| {
            Mobile::new(
                self.device,
                Machines::from_json(&self.home.read(machines::FILE).unwrap_or_default()),
                AppKey {
                    public: self.identity.public_line(),
                    authorize: self.identity.authorize_command(),
                },
            )
        });
        let machines = &mobile.machines;
        let last = || machines.get(machines.last.as_deref()?).cloned();
        let connection = machine.or_else(last).map(|m| self.connection(m));
        let link = connection
            .as_ref()
            .map_or_else(|| Box::new(Offline) as Box<dyn Link>, Connection::link);
        let name = connection.as_ref().map(|c| c.machine.name.clone());
        let (spec, state) = self.state_over(link, name, mobile);
        (spec, state, connection)
    }

    pub fn state_over(
        &self,
        link: Box<dyn Link>,
        machine: Option<String>,
        mut mobile: Mobile,
    ) -> (AppSpec<State>, State) {
        let (spec, mut state) = herdr_frontend::embedded(link, Some(self.home.clone()));
        mobile.connected = machine;
        mobile.trying.clear();
        state.set_mobile(mobile);
        (spec, state)
    }

    pub fn connection(&self, machine: Machine) -> Connection {
        let mut target = Target::new(
            machine.host.clone(),
            machine.port,
            machine.user.clone(),
            self.identity.clone(),
        );
        *target.host_key.lock().unwrap() = machine.host_key.clone();
        if let Some(command) = &machine.command {
            target.command = command.clone();
        }
        Connection {
            host_key: target.host_key.clone(),
            machine,
            target,
            log: self.log.clone(),
        }
    }
}
