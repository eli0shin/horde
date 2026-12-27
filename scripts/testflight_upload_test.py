#!/usr/bin/env python3

import http.server
import io
import json
import os
import plistlib
import subprocess
import sys
import tempfile
import threading
import unittest
import zipfile
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "testflight-upload"


def make_ipa(**changes):
    info = {
        "CFBundleIdentifier": "com.eli0shin.horde",
        "CFBundleShortVersionString": "1.2.3",
        "CFBundleVersion": "20261223.1",
        "TFInternalTestingOnly": True,
        **changes,
    }
    data = io.BytesIO()
    with zipfile.ZipFile(data, "w") as ipa:
        ipa.writestr("Payload/Horde.app/Info.plist", plistlib.dumps(info, fmt=plistlib.FMT_BINARY))
        ipa.writestr("Payload/Horde.app/horde", bytes(range(256)) * 40)
    return data.getvalue()


IPA = make_ipa()


class AppStoreConnect(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def answer(self, body, status=200):
        data = json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def handle_any(self):
        fake = self.server.fake
        length = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(length)
        path = self.path.split("?")[0]
        if path.startswith("/part/"):
            fake.parts[int(path.rsplit("/", 1)[1])] = (body, self.headers.get("X-Part"))
            return self.answer({})
        fake.authorized &= self.headers.get("Authorization", "").count(".") == 2
        fake.calls.append((self.command, path, json.loads(body) if body else None))
        if path == "/v1/apps":
            names = ["com.eli0shin.horde.beta", *fake.apps]
            return self.answer({"data": [
                {"type": "apps", "id": str(i), "attributes": {"bundleId": name, "name": "Horde"}}
                for i, name in enumerate(names)
            ]})
        if (self.command, path) == ("POST", "/v1/buildUploads"):
            return self.answer({"data": {"type": "buildUploads", "id": "up"}}, 201)
        if (self.command, path) == ("POST", "/v1/buildUploadFiles"):
            base = f"http://127.0.0.1:{self.server.server_port}/part"
            half = len(IPA) // 2
            return self.answer({"data": {"type": "buildUploadFiles", "id": "file", "attributes": {
                "uploadOperations": [
                    {"method": "PUT", "url": f"{base}/{i}", "offset": offset, "length": size,
                     "requestHeaders": [{"name": "X-Part", "value": str(i)}]}
                    for i, (offset, size) in enumerate([(0, half), (half, len(IPA) - half)])
                ],
            }}}, 201)
        if (self.command, path) == ("PATCH", "/v1/buildUploadFiles/file"):
            return self.answer({"data": {"type": "buildUploadFiles", "id": "file"}})
        if path == "/v1/buildUploads/up":
            state = fake.states.pop(0) if len(fake.states) > 1 else fake.states[0]
            return self.answer({
                "data": {"type": "buildUploads", "id": "up", "attributes": {"state": state}},
                "included": [{"type": "builds", "id": "b", "attributes": {"buildAudienceType": fake.audience}}],
            })
        return self.answer({"errors": [{"detail": "no such call"}]}, 404)

    do_GET = do_POST = do_PATCH = do_PUT = handle_any


class Fake:
    def __init__(self, states=({"state": "PROCESSING"}, {"state": "COMPLETE"}), audience="INTERNAL_ONLY",
                 apps=("com.eli0shin.horde",)):
        self.states, self.audience, self.apps = list(states), audience, apps
        self.calls, self.parts, self.authorized = [], {}, True


class TestFlightUpload(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.key = subprocess.run(
            ["openssl", "genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256"],
            check=True, capture_output=True, text=True,
        ).stdout

    def run_script(self, fake, *args, **env):
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), AppStoreConnect)
        server.fake = fake
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            return subprocess.run(
                [sys.executable, str(SCRIPT), *args],
                capture_output=True, text=True, timeout=60,
                env={
                    "PATH": os.environ["PATH"],
                    "APP_STORE_CONNECT_API_URL": f"http://127.0.0.1:{server.server_port}",
                    "APP_STORE_CONNECT_API_KEY_ID": "KEY",
                    "APP_STORE_CONNECT_API_ISSUER_ID": "ISSUER",
                    "APP_STORE_CONNECT_API_KEY_P8": self.key,
                    "TESTFLIGHT_POLL_SECONDS": "0.01",
                    **env,
                },
            )
        finally:
            server.shutdown()
            server.server_close()

    def upload(self, fake, data=IPA, **env):
        with tempfile.TemporaryDirectory() as folder:
            ipa = Path(folder) / "horde-1.2.3-ios.ipa"
            ipa.write_bytes(data)
            return self.run_script(fake, str(ipa), **env)

    def test_uploads_every_part_and_waits_for_processing(self):
        fake = Fake()
        result = self.upload(fake)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue(fake.authorized)
        self.assertEqual(b"".join(fake.parts[i][0] for i in (0, 1)), IPA)
        self.assertEqual([fake.parts[i][1] for i in (0, 1)], ["0", "1"])
        bodies = {(method, path): body for method, path, body in fake.calls}
        created = bodies["POST", "/v1/buildUploads"]["data"]
        self.assertEqual(created["attributes"], {
            "cfBundleShortVersionString": "1.2.3", "cfBundleVersion": "20261223.1", "platform": "IOS",
        })
        self.assertEqual(created["relationships"]["app"]["data"]["id"], "1")
        self.assertIs(bodies["PATCH", "/v1/buildUploadFiles/file"]["data"]["attributes"]["uploaded"], True)
        self.assertIn("TestFlight has Horde 1.2.3 (20261223.1)", result.stderr)

    def test_only_a_processed_build_is_reported_as_processed(self):
        for states, processing_seconds, reported in [
            ([{"state": "COMPLETE"}], "60", "processed=true\n"),
            ([{"state": "PROCESSING"}], "0", ""),
        ]:
            with self.subTest(states=states), tempfile.NamedTemporaryFile("r") as output:
                result = self.upload(
                    Fake(states=states), GITHUB_OUTPUT=output.name, TESTFLIGHT_PROCESSING_SECONDS=processing_seconds
                )
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(output.read(), reported)

    def test_a_rejected_build_fails_with_apples_reason(self):
        errors = [{"code": "90035", "description": "Invalid Signature."}]
        result = self.upload(Fake(states=[{"state": "FAILED", "errors": errors}]))
        self.assertEqual(result.returncode, 1)
        self.assertIn("90035: Invalid Signature.", result.stderr)

    def test_a_build_that_isnt_internal_only_fails(self):
        result = self.upload(Fake(audience="APP_STORE_ELIGIBLE"))
        self.assertEqual(result.returncode, 1)
        self.assertIn("APP_STORE_ELIGIBLE", result.stderr)

    def test_an_ipa_without_the_internal_only_mark_is_never_sent(self):
        fake = Fake()
        result = self.upload(fake, make_ipa(TFInternalTestingOnly=False))
        self.assertEqual(result.returncode, 1)
        self.assertIn("isn't marked for internal testing only", result.stderr)
        self.assertEqual(fake.calls, [])

    def test_another_app_is_never_sent(self):
        fake = Fake()
        result = self.upload(fake, make_ipa(CFBundleIdentifier="com.example.other"))
        self.assertEqual(result.returncode, 1)
        self.assertEqual(fake.calls, [])

    def test_check_uploads_nothing(self):
        fake = Fake()
        result = self.run_script(fake, "--check")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual([call[:2] for call in fake.calls], [("GET", "/v1/apps")])

    def test_an_app_the_key_cant_see_fails(self):
        result = self.run_script(Fake(apps=()), "--check")
        self.assertEqual(result.returncode, 1)
        self.assertIn("no app com.eli0shin.horde", result.stderr)


if __name__ == "__main__":
    unittest.main()
