use herdr_frontend_mobile::network::Path;

pub fn path(usable: bool, network: i64, beneath: i64) -> Path {
    Path {
        satisfied: usable,
        interfaces: [network, beneath]
            .into_iter()
            .filter(|handle| *handle != 0)
            .map(|handle| handle.to_string())
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use herdr_frontend_mobile::network::matters;

    use super::*;

    const WIFI: i64 = 432_902_426_637;
    const OTHER_WIFI: i64 = 441_492_361_229;
    const CELLULAR: i64 = 437_197_393_933;
    const VPN: i64 = 445_787_328_525;

    #[test]
    fn another_network_matters_and_so_does_the_one_beneath_a_vpn() {
        let wifi = path(true, WIFI, 0);
        assert!(!matters(None, &wifi));
        assert!(matters(Some(&wifi), &path(true, CELLULAR, 0)));
        assert!(matters(Some(&wifi), &path(true, OTHER_WIFI, 0)));
        assert!(!matters(Some(&wifi), &path(true, WIFI, 0)));
        let tunnel = path(true, VPN, WIFI);
        assert!(matters(Some(&tunnel), &path(true, VPN, CELLULAR)));
        assert!(!matters(Some(&tunnel), &path(true, VPN, WIFI)));
    }

    #[test]
    fn a_network_android_blocked_in_the_background_matters_once_its_back() {
        let blocked = path(false, WIFI, 0);
        assert!(!matters(Some(&path(true, WIFI, 0)), &blocked));
        assert!(matters(Some(&blocked), &path(true, WIFI, 0)));
        assert!(!matters(Some(&blocked), &path(false, 0, 0)));
    }
}
