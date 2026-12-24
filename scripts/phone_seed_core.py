import json
import os
import subprocess
import sys

if len(sys.argv) != 3:
    sys.exit("usage: python3 -I scripts/phone_seed_core.py HC FOLDER")
hc, folder = sys.argv[1], sys.argv[2]
if not os.environ.get("HC_SESSION", "").startswith("test-"):
    sys.exit("phone_seed_core: HC_SESSION must name a test- core, never the person's")
core = subprocess.Popen([hc, "connect"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
last = 0


def call(method, params):
    global last
    last += 1
    core.stdin.write(json.dumps({"jsonrpc": "2.0", "id": last, "method": method, "params": params}) + "\n")
    core.stdin.flush()
    while True:
        line = core.stdout.readline()
        if not line:
            sys.exit(f"phone_seed_core: {method}: the core closed the connection")
        answer = json.loads(line)
        if answer.get("id") == last:
            if "error" in answer:
                sys.exit(f"phone_seed_core: {method}: {answer['error']}")
            return answer["result"]


call("hello", {})
terminal = call(
    "terminal.run",
    {"argv": ["/bin/bash", "--norc", "-i"], "cwd": folder, "keep": True, "no_parent": True},
)["address"]
ids = {kind: kind + os.urandom(16).hex() for kind in ("sp", "tb", "p")}
pane = {"id": ids["p"], "type": "block", "content": {"terminal": terminal}}
tab = {"id": ids["tb"], "name": "", "root": {"id": ids["tb"], "type": "row", "children": [pane]}}
space = {"id": ids["sp"], "name": "phone", "folder": folder, "tabs": [tab]}
doc = call("doc.get", {"name": "herdr-app"})
call("doc.set", {"name": "herdr-app", "value": {"spaces": [space]}, "version": doc["version"]})
core.stdin.close()
core.wait(timeout=10)
print(terminal, ids["sp"])
