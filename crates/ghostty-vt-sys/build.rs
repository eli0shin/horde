use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

use sha2::{Digest, Sha256};

const VERSION: &str = "1.0.2";
const RELEASE: &str = "https://release.files.ghostty.org/libghostty-vt/1.0.2";

struct Download {
    file: &'static str,
    base: &'static str,
    sha256: &'static str,
}

const XCFRAMEWORK: Download = Download {
    file: "ghostty-vt-1.0.2.xcframework.zip",
    base: RELEASE,
    sha256: "15477209ce86ad1c944f217e925c84acf796ecc51aba7a935aaa1a7769890bd6",
};
const ANDROID_API: u32 = 33;

const PREBUILT_RELEASE: &str =
    "https://github.com/eli0shin/horde/releases/download/libghostty-vt-1.0.2-1";
const PREBUILT: &[(&str, Download)] = &[
    (
        "x86_64-linux-gnu",
        Download {
            file: "libghostty-vt-1.0.2-x86_64-linux-gnu.tar.xz",
            base: PREBUILT_RELEASE,
            sha256: "97784d63a25ab8e9edefc0e975185b49c839546da042043f7a3b8d21efc353ae",
        },
    ),
    (
        "aarch64-linux-gnu",
        Download {
            file: "libghostty-vt-1.0.2-aarch64-linux-gnu.tar.xz",
            base: PREBUILT_RELEASE,
            sha256: "5336aa5ed36a11328536df74f4f1b81c495e6f7c92d3e75b4e2cd5e827c644f5",
        },
    ),
    (
        "x86_64-linux-android.33",
        Download {
            file: "libghostty-vt-1.0.2-x86_64-linux-android.33.tar.xz",
            base: PREBUILT_RELEASE,
            sha256: "2d0cafd76bd1e55350f5588275af5ef4f521bbf3ee58ff847001ab802745677b",
        },
    ),
    (
        "aarch64-linux-android.33",
        Download {
            file: "libghostty-vt-1.0.2-aarch64-linux-android.33.tar.xz",
            base: PREBUILT_RELEASE,
            sha256: "13471d277c33e7b10deec9b3401523ada5c15478a9e219647a0dafa13454b226",
        },
    ),
];

const SLICE: &str = "ghostty-vt.xcframework/macos-arm64_x86_64";

const IOS_SLICE: &str = "ghostty-vt.xcframework/ios-arm64";
const IOS_SIM_SLICE: &str = "ghostty-vt.xcframework/ios-arm64-simulator";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=GHOSTTY_VT_CACHE_DIR");

    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let cache = cache_dir();
    let lib = out.join("lib");
    fs::create_dir_all(&lib).unwrap();

    let os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let headers = match os.as_str() {
        "macos" => link_xcframework(&cache, &out, &lib),
        "linux" | "android" => link_prebuilt(&cache, &out, &lib),
        "ios" => link_ios_slice(&cache, &out, &lib),
        other => panic!(
            "ghostty-vt-sys links libghostty-vt on macOS, iOS, Linux and Android, not {other}"
        ),
    };

    println!("cargo:rustc-link-search=native={}", lib.display());
    println!("cargo:rustc-link-lib=static=ghostty-vt");
    println!("cargo:include={}", headers.display());
    println!(
        "cargo:rustc-env=GHOSTTY_VT_INCLUDE_DIR={}",
        headers.display()
    );
    println!("cargo:rustc-env=GHOSTTY_VT_PINNED_VERSION={VERSION}");
}

fn link_xcframework(cache: &Path, out: &Path, lib: &Path) -> PathBuf {
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        other => panic!("the libghostty-vt macOS slice has no {other} architecture"),
    };
    let zip = fetch(cache, &XCFRAMEWORK);
    let dest = fresh_dir(&out.join("xcframework"));
    run(Command::new("unzip")
        .args(["-q", "-o"])
        .arg(&zip)
        .arg(format!("{SLICE}/*"))
        .arg("-d")
        .arg(&dest));
    let slice = dest.join(SLICE);
    println!("cargo:rerun-if-env-changed=LIPO");
    let lipo = env::var_os("LIPO").unwrap_or_else(|| "lipo".into());
    run(Command::new(lipo)
        .arg(slice.join("libghostty-vt.a"))
        .args(["-thin", arch, "-output"])
        .arg(lib.join("libghostty-vt.a")));
    slice.join("Headers")
}

fn link_ios_slice(cache: &Path, out: &Path, lib: &Path) -> PathBuf {
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    assert!(
        arch == "aarch64",
        "the libghostty-vt iOS slices are arm64 only, not {arch}"
    );
    let simulator = env::var("CARGO_CFG_TARGET_ABI").is_ok_and(|abi| abi == "sim");
    let slice = if simulator { IOS_SIM_SLICE } else { IOS_SLICE };
    let zip = fetch(cache, &XCFRAMEWORK);
    let dest = fresh_dir(&out.join("xcframework"));
    run(Command::new("unzip")
        .args(["-q", "-o"])
        .arg(&zip)
        .arg(format!("{slice}/*"))
        .arg("-d")
        .arg(&dest));
    let slice = dest.join(slice);
    fs::copy(
        slice.join("libghostty-vt-fat.a"),
        lib.join("libghostty-vt.a"),
    )
    .unwrap();
    slice.join("Headers")
}

fn link_prebuilt(cache: &Path, out: &Path, lib: &Path) -> PathBuf {
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    let target = if env::var("CARGO_CFG_TARGET_OS").unwrap() == "android" {
        format!("{arch}-linux-android.{ANDROID_API}")
    } else {
        format!("{arch}-linux-{}", env::var("CARGO_CFG_TARGET_ENV").unwrap())
    };
    let (_, download) = PREBUILT
        .iter()
        .find(|(key, _)| *key == target)
        .unwrap_or_else(|| {
            panic!(
                "no prebuilt libghostty-vt for {target} (scripts/prebuild-ghostty-vt makes them)"
            )
        });
    let archive = fetch(cache, download);
    let dest = fresh_dir(&out.join("prebuilt"));
    run(Command::new("tar")
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(&dest));
    fs::copy(
        dest.join("lib/libghostty-vt.a"),
        lib.join("libghostty-vt.a"),
    )
    .unwrap();
    dest.join("include")
}

fn cache_dir() -> PathBuf {
    if let Some(dir) = env::var_os("GHOSTTY_VT_CACHE_DIR").filter(|d| !d.is_empty()) {
        return PathBuf::from(dir);
    }
    let home = || {
        PathBuf::from(env::var_os("HOME").expect("HOME is unset; set GHOSTTY_VT_CACHE_DIR instead"))
    };
    if env::var("HOST").unwrap().contains("-apple-darwin") {
        return home().join("Library/Caches/ghostty-vt-sys");
    }
    env::var_os("XDG_CACHE_HOME")
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".cache"))
        .join("ghostty-vt-sys")
}

fn fetch(cache: &Path, download: &Download) -> PathBuf {
    let Download {
        file,
        base,
        sha256: expected,
    } = download;
    let path = cache.join(file);
    if path.exists() {
        let actual = sha256(&path);
        if actual == *expected {
            return path;
        }
        println!(
            "cargo:warning=cached {} has SHA-256 {actual}, expected {expected}; downloading again",
            path.display()
        );
        fs::remove_file(&path).unwrap();
    }

    fs::create_dir_all(cache)
        .unwrap_or_else(|e| panic!("cannot create cache dir {}: {e}", cache.display()));
    let part = cache.join(format!("{file}.{}.part", std::process::id()));
    let url = format!("{base}/{file}");
    run(Command::new("curl")
        .args(["--fail", "--silent", "--show-error", "--location"])
        .args(["--retry", "3", "--output"])
        .arg(&part)
        .arg(&url));
    let actual = sha256(&part);
    if actual != *expected {
        let _ = fs::remove_file(&part);
        panic!("{url} has SHA-256 {actual}, expected {expected}");
    }
    fs::rename(&part, &path).unwrap();
    path
}

fn fresh_dir(dir: &Path) -> PathBuf {
    if dir.exists() {
        fs::remove_dir_all(dir).unwrap();
    }
    fs::create_dir_all(dir).unwrap();
    dir.to_path_buf()
}

fn sha256(path: &Path) -> String {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn run(cmd: &mut Command) {
    let status = cmd
        .status()
        .unwrap_or_else(|e| panic!("cannot run {cmd:?}: {e}"));
    assert!(status.success(), "{cmd:?} failed: {status}");
}
