use std::ffi::CStr;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Route {
    pub local: IpAddr,
    pub peer: SocketAddr,
}

impl Route {
    // Android keeps the network it moved from up for a while, then ends the connections still on it.
    pub(crate) fn left(&self) -> bool {
        !has_address(self.local)
            || cfg!(target_os = "android")
                && leaves_from(self.peer).is_some_and(|now| now != self.local)
    }
}

fn leaves_from(peer: SocketAddr) -> Option<IpAddr> {
    let any: IpAddr = match peer {
        SocketAddr::V4(_) => Ipv4Addr::UNSPECIFIED.into(),
        SocketAddr::V6(_) => Ipv6Addr::UNSPECIFIED.into(),
    };
    // Connecting a datagram socket sends nothing; it only picks the way there.
    let socket = UdpSocket::bind((any, 0)).ok()?;
    socket.connect(peer).ok()?;
    socket.local_addr().ok().map(|a| unmapped(a.ip()))
}

pub(crate) fn unmapped(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        v4 => v4,
    }
}

fn has_address(ip: IpAddr) -> bool {
    networks().is_none_or(|all| all.iter().any(|(_, here)| *here == ip))
}

/// This device's addresses, each with the name of the interface it's on.
pub fn networks() -> Option<Vec<(String, IpAddr)>> {
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut list) } != 0 {
        return None;
    }
    let mut found = Vec::new();
    let mut at = list;
    while !at.is_null() {
        let node = unsafe { &*at };
        if let Some(ip) = ip_of(node.ifa_addr) {
            let name = unsafe { CStr::from_ptr(node.ifa_name) };
            found.push((name.to_string_lossy().into_owned(), ip));
        }
        at = node.ifa_next;
    }
    unsafe { libc::freeifaddrs(list) };
    Some(found)
}

fn ip_of(addr: *const libc::sockaddr) -> Option<IpAddr> {
    if addr.is_null() {
        return None;
    }
    unsafe {
        match i32::from((*addr).sa_family) {
            libc::AF_INET => {
                let v4 = &*addr.cast::<libc::sockaddr_in>();
                Some(IpAddr::V4(Ipv4Addr::from(u32::from_be(v4.sin_addr.s_addr))))
            }
            libc::AF_INET6 => {
                let v6 = &*addr.cast::<libc::sockaddr_in6>();
                Some(IpAddr::V6(Ipv6Addr::from(v6.sin6_addr.s6_addr)))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_is_here_and_a_documentation_address_isnt() {
        assert!(has_address(IpAddr::V4(Ipv4Addr::LOCALHOST)));
        assert!(!has_address("203.0.113.9".parse().unwrap()));
        assert!(!has_address("2001:db8::9".parse().unwrap()));
    }

    #[test]
    fn a_route_is_left_once_its_address_is_gone() {
        let peer = SocketAddr::from((Ipv4Addr::LOCALHOST, 22));
        assert_eq!(leaves_from(peer), Some(Ipv4Addr::LOCALHOST.into()));
        let route = |local: &str| Route {
            local: local.parse().unwrap(),
            peer,
        };
        assert!(!route("127.0.0.1").left());
        assert!(route("203.0.113.9").left());
    }
}
