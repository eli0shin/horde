#!/usr/bin/env python3

import base64
import importlib.machinery
import importlib.util
import json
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
DRAFT_APP = "Only releases with status draft may be created on draft app."


class Play(HTTPServer):
    def __init__(self, refuse=None):
        super().__init__(("127.0.0.1", 0), Handler)
        self.refuse = refuse
        self.calls = []
        self.assertion = None
        self.status = None
        self.committed = None


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def answer(self):
        play_store = self.server
        body = self.rfile.read(int(self.headers.get("Content-Length") or 0))
        if self.path == "/token":
            play_store.assertion = urllib.parse.parse_qs(body.decode())["assertion"][0]
            return self.reply(200, {"access_token": "a-token"})
        if self.headers["Authorization"] != "Bearer a-token":
            return self.reply(401, {"error": {"message": "not signed in"}})
        call = f"{self.command} {self.path}"
        play_store.calls.append(call)
        if call == f"POST {EDITS}":
            return self.reply(200, {"id": "7"})
        if call == f"POST /upload{EDITS}/7/bundles?uploadType=media" and body == b"a bundle":
            return self.reply(200, {"versionCode": 42})
        if call == f"PUT {EDITS}/7/tracks/internal":
            release = json.loads(body)["releases"]
            assert release[0]["versionCodes"] == ["42"] and len(release) == 1
            play_store.status = release[0]["status"]
            return self.reply(200, {})
        if call == f"POST {EDITS}/7:commit":
            if play_store.refuse and play_store.status == "completed":
                return self.reply(400, {"error": {"message": play_store.refuse}})
            play_store.committed = play_store.status
            return self.reply(200, {"id": "7"})
        if call == f"DELETE {EDITS}/7":
            return self.reply(204, None)
        return self.reply(404, {"error": {"message": f"no {call}"}})

    do_GET = do_POST = do_PUT = do_DELETE = answer

    def reply(self, status, value):
        body = b"" if value is None else json.dumps(value).encode()
        self.send_response(status)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


class PlayUpload(unittest.TestCase):
    def serve(self, refuse=None):
        server = Play(refuse)
        thread = threading.Thread(target=server.serve_forever)
        thread.start()
        self.addCleanup(server.server_close)
        self.addCleanup(thread.join)
        self.addCleanup(server.shutdown)
        play.API = f"http://127.0.0.1:{server.server_port}"
        play.TOKEN_URL = f"{play.API}/token"
        return server

    def test_a_bundle_goes_out_to_the_testers(self):
        server = self.serve()
        self.assertEqual(play.upload("a-token", b"a bundle"), (42, "completed"))
        self.assertEqual(server.committed, "completed")

    def test_a_draft_app_gets_a_draft_release(self):
        server = self.serve(refuse=DRAFT_APP)
        self.assertEqual(play.upload("a-token", b"a bundle"), (42, "draft"))
        self.assertEqual(server.committed, "draft")

    def test_any_other_refusal_fails_with_plays_reason(self):
        server = self.serve(refuse="Version code 42 has already been used.")
        with self.assertRaisesRegex(play.PlayError, "HTTP 400: Version code 42 has already been used."):
            play.upload("a-token", b"a bundle")
        self.assertIsNone(server.committed)

    def test_the_check_leaves_no_edit_behind(self):
        server = self.serve()
        play.Edit("a-token").discard()
        self.assertEqual(server.calls, [f"POST {EDITS}", f"DELETE {EDITS}/7"])

    def test_it_signs_in_with_the_service_accounts_key(self):
        server = self.serve()
        key = subprocess.run(["openssl", "genrsa", "2048"], check=True, capture_output=True, text=True).stdout
        account = {"type": "service_account", "client_email": "ci@horde.test", "private_key": key}
        self.assertEqual(play.access_token(play.service_account(json.dumps(account))), "a-token")
        header, claims, signature = server.assertion.split(".")
        decoded = json.loads(base64.urlsafe_b64decode(claims + "=="))
        self.assertEqual((decoded["iss"], decoded["scope"]), ("ci@horde.test", play.SCOPE))
        self.assertEqual(
            base64.urlsafe_b64decode(signature + "=="), play.sign(key, f"{header}.{claims}".encode())
        )

    def test_anything_but_a_service_account_key_is_refused_without_showing_it(self):
        for text in ("", "secret", '"secret"', '{"type": "authorized_user", "client_secret": "secret"}'):
            with self.assertRaises(play.PlayError) as refused:
                play.service_account(text)
            self.assertNotIn('"secret', str(refused.exception))


if __name__ == "__main__":
    unittest.main()
