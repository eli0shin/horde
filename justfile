bin := "target/debug/horde"

# List the recipes.
default:
    @just --list

# Build every crate.
build:
    cargo build

# Run the checks and tests CI runs.
test: check-pins
    scripts/sync-version --check
    python3 scripts/rerun_unacquired_test.py
    python3 scripts/play_upload_test.py
    python3 scripts/testflight_upload_test.py
    python3 scripts/shared_dependencies_test.py
    cargo fmt --all -- --check
    cargo clippy --all-targets --locked -- -D warnings
    cargo test --locked
    cargo clippy --locked -p ghostty-vt-sys --all-targets --features bindgen -- -D warnings
    just bindings --check

# Check the macOS app for Apple silicon from any host: clippy, and an unoptimized build linked against the macOS SDK (fetched on Linux).
darwin-check:
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ $(uname -s) == Linux && -z ${CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER:-} ]]; then
        env=$(scripts/darwin-sdk target/darwin-sdk)
        while IFS== read -r key value; do export "$key=$value"; done <<<"$env"
    fi
    rustup target add aarch64-apple-darwin
    cargo clippy --workspace --all-targets --locked --target aarch64-apple-darwin -- -D warnings
    cargo build --profile link-check --locked -p herdr-frontend --bin horde --target aarch64-apple-darwin

# Build the tests without running them.
test-build:
    cargo test --locked --no-run

# Open the app window.
run *args:
    cargo run --bin horde -- {{args}}

# Render a scene headless to target/snap/<scene>.png (`just snap --list` lists scenes).
snap scene="hello" *args: build
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "{{scene}}" = "--list" ]; then exec {{bin}} --list-scenes; fi
    mkdir -p target/snap
    {{bin}} --snap target/snap/{{scene}}.png --scene {{scene}} {{args}}
    echo target/snap/{{scene}}.png

# Run the app through the e2e scenarios on isolated cores, screenshotting each step into target/e2e/<run>/.
e2e *args:
    HERDR_E2E=1 cargo test --workspace --test e2e -- {{args}}

# Time keys from input to the screen in the release app (`--idle <seconds>`: GPU cost at rest; `--summarize <trace>`: report a trace).
latency *args:
    #!/usr/bin/env bash
    set -euo pipefail
    export HERDR_LATENCY_CWD="{{invocation_directory()}}"
    case " {{args}} " in
        *" --summarize "*) exec cargo test -q -p herdr-frontend --test latency -- {{args}} ;;
    esac
    cargo build --release -p herdr-frontend
    HERDR_LATENCY=1 HERDR_LATENCY_APP="${CARGO_TARGET_DIR:-$PWD/target}/release/horde" cargo test -p herdr-frontend --test latency -- {{args}}

# Compare the terminal renderer with Ghostty, pixel by pixel.
ghostty-diff *screens:
    scripts/ghostty-diff {{screens}}

# Build target/release/Horde.app, signed ad hoc.
bundle:
    scripts/bundle-macos

# Build the Linux download and its .sha256 into target/dist (on Linux).
package:
    scripts/release-linux

# Build the macOS .dmg and its .sha256 into target/dist (on Linux, against Apple's macOS SDK).
package-macos:
    scripts/release-macos

# Dry-run `just package-macos`'s signing with a throwaway identity, into target/dist-dry-run/.
package-dry-run:
    scripts/release-signing-dry-run

# Build the release Android bundle and APK into target/dist, signed with a throwaway key.
package-android:
    scripts/release-android --dry-run

# Build and sign the TestFlight app with a throwaway identity, into target/dist-dry-run/ (on Linux). Uploads nothing.
package-ios-dry-run:
    scripts/release-ios-dry-run

# Install Horde.app to ~/Applications and the horde and herdr-frontend commands to ~/.local/bin.
install:
    scripts/install-macos

# Regenerate assets/icon/Assets.car, herdr-frontend.icns and ios/ from herdr-frontend.icon (needs Xcode).
icon:
    scripts/make-icon

# Time N terminal panes all changing at once against the 120 Hz frame.
pane-budget:
    cargo run --release -p herdr-frontend --example pane-budget

# Time how soon a trackpad scroll shows and how closely the screen follows a flick, at 120 Hz.
scroll-latency:
    cargo run --release -p herdr-frontend --example scroll-latency

# Check the Rune pin against Rune's own patch list at the pinned rev.
check-pins:
    scripts/check-rune-pins

# Regenerate the libghostty-vt bindings (`--check` fails on a diff).
bindings *args:
    cargo run --locked -p ghostty-vt-sys --features bindgen --bin ghostty-vt-bindgen -- {{args}}

# Check that the iOS app builds, as CI's macos job does.
ios-check:
    rustup target add aarch64-apple-ios aarch64-apple-ios-sim
    IPHONEOS_DEPLOYMENT_TARGET=$(scripts/bundle-ios deployment-target) cargo clippy --locked -p herdr-frontend-ios --target aarch64-apple-ios -- -D warnings
    IPHONEOS_DEPLOYMENT_TARGET=$(scripts/bundle-ios deployment-target) cargo clippy --locked -p herdr-frontend-ios --target aarch64-apple-ios-sim -- -D warnings
    scripts/bundle-ios sim >/dev/null

# Check that the Android app builds for a phone, and print the APK's path.
android-check:
    #!/usr/bin/env bash
    set -euo pipefail
    rustup target add aarch64-linux-android
    env=$(scripts/android-env)
    while IFS== read -r key value; do export "$key=$value"; done <<<"$env"
    cargo clippy --locked -p herdr-frontend-android --target aarch64-linux-android -- -D warnings
    scripts/bundle-android arm64-v8a

# Build the Android APK into target/android: `arm64-v8a` for a phone, `x86_64` for the emulator (`--release` for a release build).
android-apk abi="arm64-v8a" *args:
    rustup target add {{ if abi == "x86_64" { "x86_64-linux-android" } else { "aarch64-linux-android" } }}
    scripts/bundle-android {{quote(abi)}} {{args}}

# Drive an x86_64 APK in an Android emulator on x86_64 Linux, against an isolated core over a local sshd, as CI's `android` does.
android-emulator apk="target/android/horde-x86_64-debug.apk" out="target/android-emulator":
    scripts/android-emulator {{quote(apk)}} {{quote(out)}}

# Build the simulator Horde.app into target/ios/sim-debug, on Linux against the Xcode subset in eli0shin/xcode-sdk (scripts/ios-sdk).
ios-sim-app:
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ $(uname -s) == Linux && -z ${XTOOL:-} ]]; then
        env=$(scripts/ios-sdk target/ios-sdk)
        while IFS== read -r key value; do export "$key=$value"; done <<<"$env"
    fi
    rustup target add aarch64-apple-ios-sim
    scripts/bundle-ios sim >/dev/null

# Drive a simulator build in Frostline on arm64 Linux, against an isolated core over a local sshd, as CI's `ios (simulator)` does.
ios-frostline app="target/ios/sim-debug/Horde.app" out="target/ios-frostline":
    scripts/ios-frostline {{quote(app)}} {{quote(out)}}

# Build the iOS app for the simulator and open it there.
ios-sim simulator="":
    scripts/ios-sim {{quote(simulator)}}

# Build the release iOS app and install and open it on the paired iPhones and iPads in reach.
ios-install device="":
    scripts/ios-install {{quote(device)}}

# Build the release iOS app, sign it for the App Store and upload it to TestFlight.
testflight *args:
    scripts/ios-testflight {{args}}

# Serve the throwaway iOS/iPadOS UI prototype to this Mac and phones or iPads on the network.
prototype-ios port="8073":
    #!/usr/bin/env bash
    set -euo pipefail
    ip="$(ipconfig getifaddr en0 2>/dev/null || hostname -I 2>/dev/null | cut -d' ' -f1 || true)"
    echo "prototype: http://localhost:{{port}}/${ip:+  (phone or iPad: http://$ip:{{port}}/)}"
    exec python3 -m http.server {{port}} --bind 0.0.0.0 --directory prototypes/ios
