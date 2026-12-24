#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod corners;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod files;
#[cfg(target_os = "android")]
mod host;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod keep;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod keys;
#[cfg(target_os = "android")]
mod logcat;
#[cfg(target_os = "android")]
mod native;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod networks;
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod pinch;
#[cfg(target_os = "android")]
mod send;
