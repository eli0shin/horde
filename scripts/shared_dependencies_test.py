#!/usr/bin/env python3

import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parent
WRAPPER = '[build]\nrustc-wrapper = "scripts/rustc-wrapper"\n'
GIT = ["git", "-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"]
DAY = 24 * 60 * 60


def write(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


class SharedDependencies(unittest.TestCase):
    """Small crates built by the real Cargo: `leaf`, whose build script writes the path it ran in into
    the crate, `middle`, which needs it, and `app`, which needs both."""

    def setUp(self):
        self.root = Path(tempfile.mkdtemp()).resolve()
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)
        self.store = self.root / "store"
        self.environment = {
            key: value
            for key, value in os.environ.items()
            if not key.startswith(("CARGO_", "RUSTC")) and key not in ("GITHUB_ACTIONS", "OUT_DIR")
        }
        self.environment |= {"HORDE_DEPENDENCIES_DIR": str(self.store), "CARGO_HOME": str(self.root / "cargo")}
        write(self.root / "leaf/Cargo.toml", '[package]\nname = "leaf"\nversion = "0.1.0"\nedition = "2024"\n')
        write(
            self.root / "leaf/build.rs",
            'fn main() {\n    println!("cargo::rerun-if-env-changed=LEAF");\n'
            '    let out = std::env::var("OUT_DIR").unwrap();\n'
            '    std::fs::write(format!("{out}/made.rs"), format!("pub const MADE: &str = {out:?};")).unwrap();\n}\n',
        )
        write(self.root / "leaf/src/lib.rs", 'include!(concat!(env!("OUT_DIR"), "/made.rs"));\n')
        self.commit("leaf")
        write(
            self.root / "middle/Cargo.toml",
            '[package]\nname = "middle"\nversion = "0.1.0"\nedition = "2024"\n[dependencies]\n'
            + self.dependency("leaf"),
        )
        write(self.root / "middle/src/lib.rs", "pub fn made() -> &'static str { leaf::MADE }\n")
        self.commit("middle")

    def commit(self, crate):
        for command in (["init", "-q"], ["add", "."], ["commit", "-qm", "change"]):
            subprocess.run([*GIT, *command], cwd=self.root / crate, check=True)

    def dependency(self, crate):
        head = subprocess.run([*GIT, "rev-parse", "HEAD"], cwd=self.root / crate, check=True, capture_output=True, text=True)
        return f'{crate} = {{ git = "file://{self.root}/{crate}", rev = "{head.stdout.strip()}" }}\n'

    def checkout(self, name):
        here = self.root / name
        write(here / ".cargo/config.toml", WRAPPER)
        self.manifest(here)
        write(here / "src/main.rs", "fn main() { assert_eq!(leaf::MADE, middle::made()); }\n")
        (here / "scripts").mkdir()
        for script in ("rustc-wrapper", "shared-dependencies"):
            shutil.copy2(SCRIPTS / script, here / "scripts")
        return here

    def manifest(self, here):
        write(
            here / "Cargo.toml",
            '[package]\nname = "app"\nversion = "0.1.0"\nedition = "2024"\n[dependencies]\n'
            + self.dependency("leaf")
            + self.dependency("middle"),
        )

    def build(self, here, *arguments, **environment):
        done = subprocess.run(
            ["cargo", *(arguments or ["build"])],
            cwd=here,
            env=self.environment | environment,
            capture_output=True,
            text=True,
        )
        self.assertEqual(done.returncode, 0, done.stderr)
        self.settle(here)
        return sorted(set(re.findall(r"^ +(?:Compiling|Checking) (\S+)", done.stderr, re.M)))

    def settle(self, here):
        """Waits for what the build left running in the background to finish."""
        deadline = time.monotonic() + 30
        while subprocess.run(["pgrep", "-f", f"{here}/scripts/shared-dependencies"], capture_output=True).stdout:
            self.assertLess(time.monotonic(), deadline, "the dependencies are still being kept")
            time.sleep(0.02)

    def test_a_new_checkout_compiles_only_its_own_crate(self):
        first = self.checkout("first")
        self.assertEqual(self.build(first), ["app", "leaf", "middle"])
        shutil.rmtree(first)
        second = self.checkout("second")
        self.assertEqual(self.build(second, "run"), ["app"])
        self.assertEqual(self.build(second), [])
        self.assertTrue((second / "target/CACHEDIR.TAG").exists())

    def test_a_build_finds_them_wherever_it_starts_and_wherever_it_writes(self):
        self.build(self.checkout("first"))
        second = self.checkout("second")
        self.assertEqual(self.build(second, CARGO_TARGET_DIR=str(self.root / "outside/target")), ["app"])
        self.assertEqual(self.build(second, CARGO_TARGET_DIR="target/other"), ["app"])
        self.assertEqual(self.build(second / "src", CARGO_TARGET_DIR="there"), ["app"])
        self.assertEqual(self.build(second / "src"), ["app"])

    def test_every_kind_of_build_is_kept_apart(self):
        first = self.checkout("first")
        self.build(first)
        self.assertEqual(self.build(first, "build", "--release"), ["app", "leaf", "middle"])
        self.assertEqual(self.build(first, "clippy"), ["app", "leaf", "middle"])
        second = self.checkout("second")
        for kind in (["clippy"], ["build", "--release"], ["build"]):
            self.assertEqual(self.build(second, *kind), ["app"], kind)

    def test_a_build_that_fails_in_its_own_crate_still_keeps_the_dependencies(self):
        first = self.checkout("first")
        write(first / "src/main.rs", "fn main() { nothing() }\n")
        with self.assertRaises(AssertionError):
            self.build(first)
        self.settle(first)
        self.assertEqual(self.build(self.checkout("second")), ["app"])

    def test_a_checkout_with_a_build_takes_what_another_one_compiled_since(self):
        first, second = self.checkout("first"), self.checkout("second")
        self.build(first)
        self.build(second)
        self.build(first, "build", "--release")
        self.assertEqual(self.build(second, "build", "--release"), ["app"])

    def test_only_a_changed_dependency_and_what_needs_it_compile_again(self):
        first = self.checkout("first")
        self.build(first)
        write(self.root / "middle/src/lib.rs", "pub fn made() -> &'static str { leaf::MADE.trim() }\n")
        self.commit("middle")
        second = self.checkout("second")
        self.assertEqual(self.build(second), ["app", "middle"])
        self.manifest(first)
        self.assertEqual(self.build(first), ["app"])

    def test_checkouts_that_compiled_the_same_crates_at_once_never_mix(self):
        first, second = self.checkout("first"), self.checkout("second")
        elsewhere = {"HORDE_DEPENDENCIES_DIR": str(self.root / "elsewhere")}
        self.build(first)
        self.build(second, **elsewhere)
        self.build(second, "build", "--release", **elsewhere)
        shutil.rmtree(second / "target/.shared-dependencies")
        keep = [second / "scripts/shared-dependencies", "keep", second / "target"]
        subprocess.run(keep, env=self.environment, check=True)
        third = self.checkout("third")
        self.assertEqual(self.build(third, "run"), ["app"])
        self.assertEqual(self.build(third, "run", "--release"), ["app"])
        self.assertEqual(self.build(second, "run"), [])

    def test_a_crate_built_against_another_copy_of_a_dependency_is_left_behind(self):
        first, second = self.checkout("first"), self.checkout("second")
        elsewhere = {"HORDE_DEPENDENCIES_DIR": str(self.root / "elsewhere")}
        self.build(first)
        self.build(second, **elsewhere)
        for folder in (".fingerprint", "deps"):
            for unit in (self.store / "debug" / folder).glob("*middle-*"):
                shutil.rmtree(unit) if unit.is_dir() else unit.unlink()
        shutil.rmtree(second / "target/.shared-dependencies")
        keep = [second / "scripts/shared-dependencies", "keep", second / "target"]
        subprocess.run(keep, env=self.environment, check=True)
        self.assertEqual(self.build(self.checkout("third"), "run"), ["app", "middle"])

    def test_a_build_replaces_dependencies_that_no_longer_fit(self):
        self.build(self.checkout("first"))
        self.assertEqual(self.build(self.checkout("second"), LEAF="1"), ["app", "leaf", "middle"])
        self.assertEqual(self.build(self.checkout("third"), LEAF="1"), ["app"])

    def test_a_replaced_dependency_takes_what_was_built_on_it_along(self):
        self.build(self.checkout("first"))
        second = self.checkout("second")
        manifest = (second / "Cargo.toml").read_text()
        write(second / "Cargo.toml", manifest.replace(self.dependency("middle"), ""))
        write(second / "src/main.rs", "fn main() { println!(\"{}\", leaf::MADE); }\n")
        self.assertEqual(self.build(second, LEAF="1"), ["app", "leaf"])
        self.assertEqual(self.build(self.checkout("third")), ["app", "leaf", "middle"])
        self.assertEqual(self.build(self.checkout("fourth"), "run"), ["app"])

    def test_a_checkout_deleted_while_its_dependencies_are_kept_leaves_nothing_broken(self):
        first = self.checkout("first")
        self.build(first, HORDE_DEPENDENCIES_DIR=str(self.root / "elsewhere"))
        shutil.rmtree(first / "target/debug/deps")
        shutil.rmtree(first / "target/.shared-dependencies")
        keep = [first / "scripts/shared-dependencies", "keep", first / "target"]
        subprocess.run(keep, env=self.environment, check=True)
        self.assertEqual(self.build(self.checkout("second")), ["app", "leaf", "middle"])
        self.assertEqual(self.build(self.checkout("third"), "run"), ["app"])

    def test_a_dependency_stored_without_its_files_is_replaced(self):
        self.build(self.checkout("first"))
        for file in (self.store / "debug/deps").glob("*leaf-*"):
            file.unlink()
        self.assertEqual(self.build(self.checkout("second")), ["app", "leaf", "middle"])
        self.assertEqual(self.build(self.checkout("third"), "run"), ["app"])

    def test_dependencies_nothing_has_built_with_for_a_month_go(self):
        first = self.checkout("first")
        self.build(first)
        self.build(first, "build", "--release")
        used, unused = (list((self.store / kind / ".fingerprint").iterdir()) for kind in ("debug", "release"))
        for unit in [*used, *unused]:
            os.utime(unit, (time.time() - 31 * DAY,) * 2)
        write(first / "src/main.rs", "fn main() { println!(\"{}\", leaf::MADE == middle::made()); }\n")
        self.build(first)
        self.assertTrue(all(unit.exists() for unit in used))
        left = [name for folder in (".fingerprint", "build", "deps") for name in os.listdir(self.store / "release" / folder)]
        self.assertEqual(left, [])


class AndroidNdk(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp()).resolve()
        self.addCleanup(shutil.rmtree, self.root, ignore_errors=True)

    def sdk(self, name):
        script = (SCRIPTS / "android-env").read_text()
        version, api = (re.search(rf"^{key}=(.+)", script, re.M)[1] for key in ("ndk_version", "api"))
        ndk = self.root / name / "ndk" / version
        for host in ("linux-x86_64", "darwin-x86_64"):
            for target in ("aarch64", "x86_64"):
                clang = ndk / f"toolchains/llvm/prebuilt/{host}/bin/{target}-linux-android{api}-clang"
                write(clang, "#!/bin/sh\n")
                clang.chmod(0o755)
        write(ndk / "source.properties", "")
        return self.root / name

    def linker(self, sdk):
        home = {"HOME": str(self.root), "XDG_CACHE_HOME": str(self.root / "caches"), "ANDROID_HOME": str(sdk)}
        done = subprocess.run([SCRIPTS / "android-env"], env=os.environ | home, capture_output=True, text=True)
        self.assertEqual(done.returncode, 0, done.stderr)
        return Path(re.search(r"^CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=(.+)", done.stdout, re.M)[1])

    def copies_take_no_space(self):
        write(self.root / "file", "")
        copy = ["cp", "-c"] if sys.platform == "darwin" else ["cp", "--reflink=always"]
        return subprocess.run([*copy, "file", "copy"], cwd=self.root, capture_output=True).returncode == 0

    def test_checkouts_with_their_own_sdk_share_one_linker(self):
        first, second = self.sdk("first"), self.sdk("second")
        linker = self.linker(first)
        self.assertEqual(self.linker(second), linker)
        shutil.rmtree(first)
        self.assertEqual(self.linker(second), linker)
        self.assertTrue(linker.exists())

    def test_deleting_the_sdk_it_came_from_leaves_the_linker(self):
        if not self.copies_take_no_space():
            self.skipTest("copies take space on this disk, so the linker is a link")
        first = self.sdk("first")
        linker = self.linker(first)
        shutil.rmtree(first)
        self.assertTrue(linker.exists())

    def test_a_link_from_before_becomes_a_copy(self):
        if not self.copies_take_no_space():
            self.skipTest("copies take space on this disk, so the linker is a link")
        first = self.sdk("first")
        copy = self.linker(first).parents[5]
        shutil.rmtree(copy)
        copy.symlink_to(first / "ndk" / copy.name)
        linker = self.linker(first)
        self.assertFalse(copy.is_symlink())
        shutil.rmtree(first)
        self.assertTrue(linker.exists())
        self.assertEqual(os.listdir(copy.parent), [copy.name])


if __name__ == "__main__":
    unittest.main()
