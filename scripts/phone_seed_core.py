import json
import os
import subprocess
import sys

if len(sys.argv) not in (3, 4) or sys.argv[3:] not in ([], ["--agent"]):
    sys.exit("usage: python3 -I scripts/phone_seed_core.py HC FOLDER [--agent]")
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


def new_id(kind):
    return kind + os.urandom(16).hex()


def tab(argv, name=""):
    terminal = call("terminal.run", {"argv": argv, "cwd": folder, "keep": True, "no_parent": True})["address"]
    pane = {"id": new_id("p"), "type": "block", "content": {"terminal": terminal}}
    tab_id = new_id("tb")
    return terminal, {"id": tab_id, "name": name, "root": {"id": tab_id, "type": "row", "children": [pane]}}


AGENT = r"""printf '\033]2;helper\007\033]7501;state=idle:app=pi\033\\the agent has the screen\n'; exec sleep 100000"""

call("hello", {})
terminal, shell = tab(["/bin/bash", "--norc", "-i"])
tabs = [shell]
if sys.argv[3:]:
    tabs.append(tab(["/bin/sh", "-c", AGENT], "helper")[1])
space = {"id": new_id("sp"), "name": "phone", "folder": folder, "tabs": tabs}
doc = call("doc.get", {"name": "herdr-app"})
call("doc.set", {"name": "herdr-app", "value": {"spaces": [space]}, "version": doc["version"]})
core.stdin.close()
core.wait(timeout=10)
print(terminal, space["id"])
