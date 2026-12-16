use std::sync::Arc;

use herdr_client::{Connection, Transport};
use herdr_proto::TerminalSet;
use herdr_proto::methods::ServerStatus;
use herdr_shared::document::machine_of;

pub type EarlierLogin = Arc<dyn Fn(u32) -> bool + Send + Sync>;

pub fn earlier_login() -> EarlierLogin {
    #[cfg(target_os = "macos")]
    {
        Arc::new(|pid| {
            let ours = session::of(std::process::id());
            ours.is_some() && session::of(pid).is_some_and(|theirs| Some(theirs) != ours)
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        Arc::new(|_| false)
    }
}

pub fn applies(transport: &Transport) -> bool {
    #[allow(unreachable_patterns)]
    let local = match transport {
        Transport::Hc(_) => true,
        #[cfg(unix)]
        Transport::Socket(_) => true,
        _ => false,
    };
    cfg!(target_os = "macos") && local
}

pub fn stranded(terminals: &TerminalSet) -> Vec<u32> {
    terminals
        .iter()
        .filter(|t| t.is_live() && t.keep && machine_of(&t.address).is_none())
        .filter_map(|t| t.pid)
        .collect()
}

pub fn reopen(connection: Connection, pids: Vec<u32>, earlier: EarlierLogin) {
    if pids.is_empty() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("hc-relogin".into())
        .spawn(move || {
            let status = match connection.call(ServerStatus::default()).wait() {
                Ok(status) => status,
                Err(e) => {
                    eprintln!("horde: can't check terminals left by an earlier login: {e}");
                    return;
                }
            };
            let next = status.holder.map_or(status.pid, |h| h.pid);
            if earlier(next) {
                return;
            }
            for pid in pids {
                if earlier(pid) {
                    kill(pid);
                }
            }
        });
    if let Err(e) = spawned {
        eprintln!("horde: can't check terminals left by an earlier login: {e}");
    }
}

#[cfg(target_os = "macos")]
fn kill(pid: u32) {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return;
    };
    if unsafe { libc::kill(pid, libc::SIGKILL) } != 0 {
        let e = std::io::Error::last_os_error();
        eprintln!("horde: can't end process {pid} left by an earlier login: {e}");
    }
}

#[cfg(not(target_os = "macos"))]
fn kill(_pid: u32) {}

#[cfg(target_os = "macos")]
mod session {
    use libc::{c_int, kern_return_t, mach_msg_type_number_t, mach_port_t, natural_t};

    const TASK_AUDIT_TOKEN: natural_t = 15;
    const AUDIT_TOKEN_WORDS: usize = 8;
    const ASID: usize = 6;

    unsafe extern "C" {
        static mach_task_self_: mach_port_t;
        fn task_name_for_pid(
            task: mach_port_t,
            pid: c_int,
            name: *mut mach_port_t,
        ) -> kern_return_t;
        fn task_info(
            task: mach_port_t,
            flavor: natural_t,
            info: *mut c_int,
            count: *mut mach_msg_type_number_t,
        ) -> kern_return_t;
        fn mach_port_deallocate(task: mach_port_t, name: mach_port_t) -> kern_return_t;
    }

    pub fn of(pid: u32) -> Option<u32> {
        let pid = c_int::try_from(pid).ok()?;
        let mut name: mach_port_t = 0;
        let mut token = [0u32; AUDIT_TOKEN_WORDS];
        let mut count = AUDIT_TOKEN_WORDS as mach_msg_type_number_t;
        unsafe {
            if task_name_for_pid(mach_task_self_, pid, &mut name) != libc::KERN_SUCCESS {
                return None;
            }
            let read = task_info(
                name,
                TASK_AUDIT_TOKEN,
                token.as_mut_ptr().cast(),
                &mut count,
            );
            mach_port_deallocate(mach_task_self_, name);
            (read == libc::KERN_SUCCESS).then_some(token[ASID])
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn a_process_started_in_this_login_is_not_from_an_earlier_one() {
        let mut child = std::process::Command::new("/bin/sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let earlier = earlier_login();
        let here = session::of(std::process::id());
        assert!(here.is_some());
        assert_eq!(session::of(child.id()), here);
        assert!(!earlier(child.id()));
        assert!(!earlier(std::process::id()));
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!earlier(child.id()));
    }
}
