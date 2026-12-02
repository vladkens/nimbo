# Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo
# /// script
# requires-python = ">=3.11"
# ///
"""Checks what UI Automation clients (Narrator, NVDA) see of the examples in a Windows test VM.

Cross-builds the examples for the guest's CPU (`cargo xwin`), copies them and the dumper
(scripts/uia-dump.ps1, a UIAutomationClient client compiled by the guest's PowerShell) to the VM,
starts each example on the guest's desktop, then runs its scenario through the dumper, also on
the desktop (a client in SSH's session sees no windows): a dump, keys, actions (invoke, focus, a
hit, the patterns' methods), the events seen, a dump again; takes a screenshot, quits the example and prints everything.

The VM is trivm's (https://github.com/vladkens/trivm, `trivm` on PATH): the one named in
TRIVM_VM, else `windows-11`, made with `trivm create windows-11`.
`trivm run windows-11 -- uv run scripts/uia-check.py` runs it on a clone deleted after. Nothing
opens on this machine.

uv run scripts/uia-check.py [example...]      default: counter gallery (each scenario of theirs)
"""

import os
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VM = os.environ.get("TRIVM_VM", "windows-11")
OUT = ROOT / "target/uia"
GUEST = "C:\\Users\\user\\nimbo"

# By the example and its arguments: the dumper's ops (see its header), run in order, split at "; ".
# Tab moves the focus through the buttons, a toggle, a field; the events say what a screen reader
# is told.
TABS = "front; sleep 0.5; dump" + "; key {TAB}; sleep 0.5" * 3 + "; events; focused"
SCENARIOS = {
    "counter": TABS + "; hit Button:Reset; invoke Button:+; sleep 0.5; events"
    "; invoke Button:Reset; sleep 0.5; events; dump",
    # The whole gallery: the sidebar's next page, whose new content is a structure change.
    "gallery": "front; sleep 1; key {TAB}; sleep 0.5; key {DOWN}; sleep 1; events; focused",
    "gallery button": TABS,
    # A menu opened and closed: elements come and go.
    "gallery menu": "front; sleep 0.5; invoke Button:Actions; sleep 1; events; dump; key {ESC}"
    "; sleep 0.5; events",
    "gallery switch": TABS + "; toggle Button:Live; sleep 0.5; events; dump",
    "gallery check-box": "front; sleep 0.5; toggle CheckBox:Wrap; sleep 0.5; events; dump",
    # Selection: a segment, a tab, a row; a list's rows out of view scrolled to.
    "gallery segmented-picker": "front; sleep 0.5; select RadioButton:Grid 12; sleep 0.5; events"
    "; dump",
    "gallery tabs": "front; sleep 0.5; select TabItem:Advanced; sleep 0.5; events; dump",
    "gallery list": "front; sleep 0.5; dump; scrollinto ListItem:Row 7; sleep 0.5; events; dump"
    "; select ListItem:Row 2; sleep 0.5; events; addsel ListItem:Row 4; sleep 0.5; events"
    "; removesel ListItem:Row 2; sleep 0.5; events; dump",
    "gallery lazy-column": "front; sleep 0.5; scroll Pane:=50; sleep 1; events; dump",
    # Values: a slider set by steps, a pop-up opened and closed, a disclosure.
    "gallery slider": "front; sleep 0.5; focus Slider:Zoom; setrange Slider:Zoom=100; sleep 0.5"
    "; events; dump",
    "gallery picker": "front; sleep 0.5; expand ComboBox:Size; sleep 1; events; dump"
    "; collapse ComboBox:Size; sleep 0.5; events",
    "gallery disclosure-group": "front; sleep 0.5; collapse Button:Remotes; sleep 0.5; events"
    "; expand Button:Remotes; sleep 0.5; events",
    "gallery dialog": "front; sleep 0.5; invoke Button:Delete…; sleep 1; events; dump"
    "; close Window:Delete the file?; sleep 0.5; events; dump; close Window:Gallery; sleep 1"
    "; alive",
    # Text: typed, set, read by words and lines, a part selected.
    "gallery text-field": TABS + "; key abc; sleep 0.5; events; dump; text Edit:Name"
    "; setvalue Edit:Name=Hello wide world; sleep 0.5; events; seltext Edit:Name=6,4"
    "; sleep 0.5; events; text Edit:Name",
    "gallery multi-line-field": "front; sleep 0.5; focus Edit:Notes; setvalue Edit:Notes=One two"
    " three four five six seven eight nine ten eleven twelve\\nAnother line; sleep 0.5"
    "; text Edit:Notes; key ^{END}{ENTER}3{ENTER}4{ENTER}5{ENTER}6{ENTER}7; sleep 0.5; events"
    "; showtext Edit:Notes=0,3; sleep 0.5; events; dump",
    "gallery secure-field": "front; sleep 0.5; setvalue Edit:Password=secret; sleep 0.5"
    "; events; dump",
    # Read as they change: an announcement, a live text.
    "gallery accessibility-announcement": "front; sleep 0.5; invoke Button:Send; sleep 0.5"
    "; events",
    "gallery updates-frequently": "front; sleep 0.5; setrange Slider:=80; sleep 0.5; events",
}


def run(*cmd: str, check: bool = True) -> str:
    rs = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if check and rs.returncode != 0:
        raise SystemExit(f"uia-check: {' '.join(cmd)} failed:\n{rs.stderr or rs.stdout}")

    return rs.stdout


def guest(line: str, check: bool = True) -> str:
    """A PowerShell line run in the guest; `desktop <program>` starts it on its desktop."""
    return run("trivm", "exec", VM, line, check=check)


def started(name: str) -> str:
    """The pid of the guest's process `name` once it runs, waiting up to 10 s."""
    for _ in range(40):
        pid = guest(f"(Get-Process {name} -ErrorAction SilentlyContinue).Id", check=False).strip()
        if pid:
            return pid.split()[0]

        time.sleep(0.25)

    raise SystemExit(f"uia-check: {name} did not start")


def drive(pid: str, ops: list[str]) -> None:
    """Runs `ops` through the dumper on the app `pid` and prints what it says."""
    local = OUT / "ops.txt"
    local.write_text("\n".join(ops) + "\n")
    run("trivm", "cp", str(local), f"{VM}:{GUEST}\\ops.txt")
    out = f"{GUEST}\\out.txt"
    guest(f"Remove-Item -ErrorAction SilentlyContinue {out}", check=False)
    dumper = f"{GUEST}\\uia-dump.ps1 -Id {pid} -Ops {GUEST}\\ops.txt -Out {out}"
    guest(f"desktop powershell -WindowStyle Hidden -ExecutionPolicy Bypass -File {dumper}")
    for _ in range(120):
        if guest(f"Test-Path {out}").strip() == "True":
            break

        time.sleep(0.5)
    else:
        raise SystemExit("uia-check: the dumper wrote nothing in 60 s")

    print(guest(f"Get-Content -Encoding UTF8 {out}"), flush=True)


def shoot(name: str) -> None:
    """A screenshot of the guest's screen, to target/uia/<name>.png."""
    out = OUT / f"{name}.png"
    run("trivm", "shot", VM, str(out))
    print(f"screenshot: {out}")


def main() -> None:
    # An example with no scenario of its own gets a dump.
    asked = sys.argv[1:] or list(dict.fromkeys(k.split()[0] for k in SCENARIOS))
    runs = [k for e in asked for k in [k for k in SCENARIOS if k.split()[0] == e] or [e]]
    examples = list(dict.fromkeys(k.split()[0] for k in runs))
    OUT.mkdir(parents=True, exist_ok=True)

    cpu = guest("$env:PROCESSOR_ARCHITECTURE").strip()
    triple = {"ARM64": "aarch64-pc-windows-msvc", "AMD64": "x86_64-pc-windows-msvc"}[cpu]
    args = [a for e in examples for a in ("--example", e)]
    build = ["cargo", "xwin", "build", "--release", "--target", triple, *args]
    subprocess.run(build, cwd=ROOT, check=True)

    # A running exe can't be written over.
    guest(f"Stop-Process -Name {','.join(examples)} -ErrorAction SilentlyContinue", check=False)
    guest(f"New-Item -ItemType Directory -Force {GUEST} | Out-Null")
    bins = [ROOT / "target" / triple / "release/examples" / f"{e}.exe" for e in examples]
    for b in bins + [ROOT / "scripts/uia-dump.ps1"]:
        run("trivm", "cp", str(b), f"{VM}:{GUEST}\\{b.name}")

    for key in runs:
        example, *argv = key.split()
        print(f"== {key}", flush=True)
        guest(f"Stop-Process -Name {example} -ErrorAction SilentlyContinue", check=False)
        try:
            guest(f"desktop {GUEST}\\{example}.exe {' '.join(argv)}")
            pid = started(example)
            time.sleep(1.5)
            drive(pid, SCENARIOS.get(key, "front; dump").split("; "))
            shoot("-".join(key.split()))
        finally:
            guest(f"Stop-Process -Name {example} -ErrorAction SilentlyContinue", check=False)


if __name__ == "__main__":
    main()
