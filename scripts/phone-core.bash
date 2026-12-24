# Sourced by scripts/ios-frostline and scripts/android-emulator: an isolated core with one bash
# pane, behind a private sshd that takes the app's key, and the app files that name it. The script sets hc and out.
# shellcheck shell=bash disable=SC2154

for var in $(compgen -e); do [[ $var == HC_* ]] && unset "$var"; done

phone_core_start() {
    local name=$1 seeded
    port=$2
    shift 2
    scratch=$(mktemp -d "/tmp/horde-$name.XXXXXX")
    core_env=(
        HC_SESSION="test-$name-$$" SHELL=/bin/bash
        XDG_STATE_HOME="$scratch/core/state" XDG_CONFIG_HOME="$scratch/core/config"
        XDG_RUNTIME_DIR="$scratch/core/run" XDG_DATA_HOME="$scratch/core/data" XDG_CACHE_HOME="$scratch/core/cache"
    )
    mkdir -p "$scratch"/core/{state,config,run,data,cache} "$scratch/home/.local/bin" "$scratch/ssh"
    ln -s "$(realpath "$hc")" "$scratch/home/.local/bin/hc"
    chmod 700 "$scratch/core/run"
    seeded=$(timeout 60 env "${core_env[@]}" python3 -I scripts/phone_seed_core.py "$hc" "$scratch/home" "$@") ||
        { echo "$name: seeding the core failed" >&2; return 1; }
    read -r terminal space <<<"$seeded"
}

hcx() { timeout 20 env "${core_env[@]}" "$hc" "$@"; }

phone_core_sshd() {
    ssh-keygen -q -t ed25519 -N '' -f "$scratch/ssh/host_key"
    ssh-keygen -q -t ed25519 -N '' -C 'Horde in a test' -f "$scratch/ssh/app_key"
    cp "$scratch/ssh/app_key.pub" "$scratch/ssh/authorized_keys"
    cat >"$scratch/ssh/sshd_config" <<CONFIG
Port $port
ListenAddress 127.0.0.1
HostKey $scratch/ssh/host_key
AuthorizedKeysFile $scratch/ssh/authorized_keys
PidFile $scratch/ssh/sshd.pid
UsePAM no
PasswordAuthentication no
KbdInteractiveAuthentication no
StrictModes no
AllowUsers $(id -un)
SetEnv HOME=$scratch/home ${core_env[*]}
CONFIG
    /usr/sbin/sshd -f "$scratch/ssh/sshd_config" -E "$out/sshd.log" || { echo 'sshd did not start' >&2; return 1; }
    timeout 30 ssh -i "$scratch/ssh/app_key" -p "$port" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o BatchMode=yes \
        127.0.0.1 "$(printf '%q ' env "${core_env[@]}" "$hc" ls --json)" >/dev/null ||
        { echo 'ssh to the private sshd failed' >&2; return 1; }
}

phone_app_files() {
    local folder=$1 host=$2
    mkdir -p "$folder/state/ssh" "$folder/config"
    cp "$scratch/ssh/app_key" "$folder/state/ssh/id_ed25519"
    python3 -I - "$folder/state/machines.json" "$host" "$(id -un)" "$port" \
        "$(printf '%q ' env "${core_env[@]}" "$hc" connect)" <<'PY'
import json, sys
path, host, user, port, command = sys.argv[1:]
machine = {"name": "runner", "host": host, "port": int(port), "user": user, "command": command}
open(path, "w").write(json.dumps({"list": [machine], "last": "runner"}, indent=2))
PY
}

phone_core_attached() {
    hcx get "$terminal" --json >"$out/terminal.json" 2>/dev/null
    python3 -I -c 'import json,sys; sys.exit(json.load(open(sys.argv[1])).get("cols") == 200)' "$out/terminal.json"
}

phone_core_cols() {
    hcx get "$terminal" --json 2>/dev/null | python3 -I -c 'import json,sys; print(json.load(sys.stdin).get("cols") or 0)'
}

phone_core_detached() {
    hcx get "$terminal" --json >"$out/terminal.json" 2>/dev/null
    python3 -I -c 'import json,sys; sys.exit(json.load(open(sys.argv[1])).get("cols") != 200)' "$out/terminal.json"
}

phone_core_label() {
    hcx get "$terminal" --json >"$out/terminal.json" 2>/dev/null
    python3 -I -c 'import json,sys; print((json.load(open(sys.argv[1])).get("labels") or {}).get(sys.argv[2], ""))' \
        "$out/terminal.json" "$1"
}

phone_core_second_tab() {
    hcx run --bg --keep --no-parent --cwd "$scratch/home" --label "herdr.space=$space" \
        --label "herdr.tab=tb$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')" --label "herdr.focus_from=$terminal" \
        -- /bin/bash --norc -c "echo $1; exec /bin/bash --norc -i" >"$out/second-tab.json" || return 1
    terminal=$(python3 -I -c 'import json,sys; print(json.load(open(sys.argv[1]))["address"])' "$out/second-tab.json")
}

phone_core_printed() {
    hcx read "$terminal" >"$out/terminal.txt" 2>/dev/null
    grep -qx "$1" "$out/terminal.txt"
}

phone_core_shows() {
    hcx read "$terminal" >"$out/terminal.txt" 2>/dev/null
    grep -qF -- "$1" "$out/terminal.txt"
}

phone_core_stop() {
    [[ -n ${scratch:-} ]] || return 0
    [[ -f $scratch/ssh/sshd.pid ]] && kill "$(cat "$scratch/ssh/sshd.pid")" 2>/dev/null
    hcx server stop >/dev/null 2>&1
    rm -rf "$scratch"
}
