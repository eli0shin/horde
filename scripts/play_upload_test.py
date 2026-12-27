#!/usr/bin/env python3

import base64
import hashlib
import importlib.machinery
import importlib.util
import json
import re
import subprocess
import sys
import threading
import unittest
import urllib.parse
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path

sys.dont_write_bytecode = True
_loader = importlib.machinery.SourceFileLoader(
    "play_upload", str(Path(__file__).resolve().parent / "play-upload")
)
_spec = importlib.util.spec_from_loader("play_upload", _loader)
play = importlib.util.module_from_spec(_spec)
_loader.exec_module(play)

EDITS = f"/androidpublisher/v3/applications/{play.PACKAGE}/edits"
INSERT = f"POST {EDITS}"
UPLOAD = f"POST /upload{EDITS}/ID/bundles?uploadType=media"
BUNDLES = f"GET {EDITS}/ID/bundles"
TRACK = f"PUT {EDITS}/ID/tracks/internal"
COMMIT = f"POST {EDITS}/ID:commit"
RELEASED = f"GET {EDITS}/ID/tracks/internal"
DISCARD = f"DELETE {EDITS}/ID"
DRAFT_APP = "Only releases with status draft may be created on draft app."
# What Play does with a call it doesn't answer properly.
IGNORED, DONE, DROPPED = "ignored", "done", "done, and the connection drops"
CUT_OFF = "done, and the connection drops in the middle of the error"


class Play(HTTPServer):
    def __init__(self, refuse=None, outages=None):
        super().__init__(("127.0.0.1", 0), Handler)
        self.refuse = refuse
        self.outages = {call: list(outage) for call, outage in (outages or {}).items()}
        self.calls = []
        self.assertion = None
        self.edit = None
        self.edits = 0
        self.bundles = [{"versionCode": 41, "sha256": hashlib.sha256(b"an older bundle").hexdigest()}]
        self.status = None
        self.committed = []

    def do(self, call, edit, body):
        if call == INSERT:
            self.edit = 7 + self.edits
            self.edits += 1
            return 200, {"id": str(self.edit)}
        if edit != self.edit:
            return 400, {"error": {"message": "This Edit has been deleted."}}
        if call == UPLOAD and body == b"a bundle":
            if len(self.bundles) > 1:
                return 403, {"error": {"message": "APK specifies a version code that has already been used."}}
            self.bundles.append({"versionCode": 42, "sha256": hashlib.sha256(body).hexdigest()})
            return 200, self.bundles[-1]
        if call == BUNDLES:
            return 200, {"bundles": self.bundles}
        if call == TRACK:
            release = json.loads(body)["releases"]
            assert release[0]["versionCodes"] == ["42"] and len(release) == 1
            self.status = release[0]["status"]
            return 200, {}
        if call == COMMIT:
            if self.refuse and self.status == "completed":
                return 400, {"error": {"message": self.refuse}}
            self.committed.append(self.status)
            self.edit = None
            return 200, {"id": str(edit)}
        if call == RELEASED:
            codes = ["42"] if self.committed else ["41"]
            return 200, {"track": "internal", "releases": [{"versionCodes": codes, "status": "completed"}]}
        if call == DISCARD:
            self.edit = None
            return 204, None
        return 404, {"error": {"message": f"no {call}"}}


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def answer(self):
        play_store = self.server
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        edit = re.search(r"(?<=/edits/)\d+", self.path)
        path = self.path.replace(f"/edits/{edit[0]}", "/edits/ID") if edit else self.path
        call = f"{self.command} {path}"
        outage = play_store.outages.get(call)
        outage = outage.pop(0) if outage else None
        if call != "POST /token":
            play_store.calls.append(call)
        if outage != IGNORED:
            answer = self.sign_in(body) if call == "POST /token" else self.edit(call, edit and int(edit[0]), body)
        if outage == DROPPED:
            self.close_connection = True
        elif outage == CUT_OFF:
            self.reply(503, {"error": {"message": "The service is"}}, missing=20)
        elif outage:
            self.reply(503, {"error": {"message": "The service is currently unavailable."}})
        else:
            self.reply(*answer)

    def sign_in(self, body):
        self.server.assertion = urllib.parse.parse_qs(body.decode())["assertion"][0]
        return 200, {"access_token": "a-token"}

    def edit(self, call, edit, body):
        if self.headers["Authorization"] != "Bearer a-token":
            return 401, {"error": {"message": "not signed in"}}
        return self.server.do(call, edit, body)

    do_GET = do_POST = do_PUT = do_DELETE = answer

    def reply(self, status, value, missing=0):
        body = b"" if value is None else json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Length", str(len(body) + missing))
        self.end_headers()
        self.wfile.write(body)


class PlayUpload(unittest.TestCase):
    def serve(self, refuse=None, outages=None):
        server = Play(refuse, outages)
        thread = threading.Thread(target=server.serve_forever, args=(0.01,))
        thread.start()
        self.addCleanup(server.server_close)
        self.addCleanup(thread.join)
        self.addCleanup(server.shutdown)
        play.API = f"http://127.0.0.1:{server.server_port}"
        play.TOKEN_URL = f"{play.API}/token"
        play.RETRY_SECONDS = (0, 0, 0)
        return server

    def test_a_bundle_goes_out_to_the_testers(self):
        server = self.serve()
        self.assertEqual(play.upload("a-token", b"a bundle"), (42, "completed"))
        self.assertEqual(server.committed, ["completed"])

    def test_a_draft_app_gets_a_draft_release(self):
        server = self.serve(refuse=DRAFT_APP)
        self.assertEqual(play.upload("a-token", b"a bundle"), (42, "draft"))
        self.assertEqual(server.committed, ["draft"])

    def test_any_other_refusal_fails_with_plays_reason(self):
        server = self.serve(refuse="Version code 42 has already been used.")
        with self.assertRaisesRegex(play.PlayError, "HTTP 400: Version code 42 has already been used."):
            play.upload("a-token", b"a bundle")
        self.assertEqual(server.committed, [])
        self.assertEqual(server.calls, [INSERT, UPLOAD, TRACK, COMMIT])

    def test_an_outage_at_any_step_releases_the_bundle_once(self):
        for call in (INSERT, UPLOAD, TRACK, COMMIT):
            for outage in ([IGNORED], [DONE], [DROPPED], [CUT_OFF], [IGNORED, IGNORED, DONE]):
                with self.subTest(call=call, outage=outage):
                    server = self.serve(outages={call: outage})
                    self.assertEqual(play.upload("a-token", b"a bundle"), (42, "completed"))
                    self.assertEqual(server.committed, ["completed"])

    def test_an_outage_while_looking_for_what_got_through_is_ridden_out_too(self):
        for lost, look in ((UPLOAD, BUNDLES), (COMMIT, RELEASED), (COMMIT, DISCARD)):
            for outage in (IGNORED, DONE):
                with self.subTest(look=look, outage=outage):
                    server = self.serve(outages={lost: [DONE], look: [outage]})
                    self.assertEqual(play.upload("a-token", b"a bundle"), (42, "completed"))
                    self.assertEqual(server.committed, ["completed"])
                    self.assertEqual(server.calls.count(look), 2)

    def test_an_outage_at_the_commit_of_a_draft_app_still_gets_a_draft_release(self):
        server = self.serve(refuse=DRAFT_APP, outages={COMMIT: [IGNORED]})
        self.assertEqual(play.upload("a-token", b"a bundle"), (42, "draft"))
        self.assertEqual(server.committed, ["draft"])

    def test_an_outage_that_lasts_fails_with_nothing_released(self):
        for call in (INSERT, UPLOAD, TRACK, COMMIT):
            with self.subTest(call=call):
                server = self.serve(outages={call: [IGNORED] * 4})
                with self.assertRaisesRegex(play.PlayError, "^HTTP 503: The service is currently unavailable.$"):
                    play.upload("a-token", b"a bundle")
                self.assertEqual(server.calls.count(call), 4)
                self.assertEqual(server.committed, [])

    def test_a_release_that_got_through_a_lasting_outage_isnt_reported_as_failed(self):
        server = self.serve(outages={COMMIT: [IGNORED, IGNORED, IGNORED, DONE]})
        self.assertEqual(play.upload("a-token", b"a bundle"), (42, "completed"))
        self.assertEqual(server.committed, ["completed"])

    def test_it_says_when_it_cant_tell_whether_the_release_is_out(self):
        self.serve(outages={COMMIT: [DONE], RELEASED: [IGNORED] * 4})
        with self.assertRaisesRegex(play.PlayError, "The release may be out"):
            play.upload("a-token", b"a bundle")

    def test_signing_in_rides_out_an_outage(self):
        self.serve(outages={"POST /token": [IGNORED, DROPPED]})
        self.assertEqual(play.access_token(self.account()), "a-token")

    def test_the_check_leaves_no_edit_behind(self):
        server = self.serve()
        play.Edit("a-token").discard()
        self.assertEqual(server.calls, [INSERT, DISCARD])
        self.assertIsNone(server.edit)

    def test_the_check_rides_out_an_outage(self):
        for outage in (IGNORED, DONE):
            with self.subTest(outage=outage):
                server = self.serve(outages={INSERT: [IGNORED], DISCARD: [outage]})
                play.Edit("a-token").discard()
                self.assertIsNone(server.edit)

    def account(self):
        key = subprocess.run(["openssl", "genrsa", "2048"], check=True, capture_output=True, text=True).stdout
        return {"type": "service_account", "client_email": "ci@horde.test", "private_key": key}

    def test_it_signs_in_with_the_service_accounts_key(self):
        server = self.serve()
        account = self.account()
        self.assertEqual(play.access_token(play.service_account(json.dumps(account))), "a-token")
        header, claims, signature = server.assertion.split(".")
        decoded = json.loads(base64.urlsafe_b64decode(claims + "=="))
        self.assertEqual((decoded["iss"], decoded["scope"]), ("ci@horde.test", play.SCOPE))
        self.assertEqual(
            base64.urlsafe_b64decode(signature + "=="),
            play.sign(account["private_key"], f"{header}.{claims}".encode()),
        )

    def test_anything_but_a_service_account_key_is_refused_without_showing_it(self):
        for text in ("", "secret", '"secret"', '{"type": "authorized_user", "client_secret": "secret"}'):
            with self.assertRaises(play.PlayError) as refused:
                play.service_account(text)
            self.assertNotIn('"secret', str(refused.exception))


if __name__ == "__main__":
    unittest.main()
