# Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo
# /// script
# requires-python = ">=3.11"
# ///
"""The gallery's input method bundle, as an app ships its own (nimbo::input_method): builds the
`input_method` example and puts it into `target/release/examples/Gallery Input.app` with the
Info.plist the example prints (`input_method::info_plist`), signed with the identity in `$SIGN`
(ad hoc without it). The gallery's Insert into an app block finds it beside its binary; copy both
together to try it in a VM, never install it on the developer's own Mac.

uv run scripts/input-method.py
"""

import os
import shutil
import subprocess
import sys
from pathlib import Path

ID = "com.example.inputmethod.gallery"
NAME = "Gallery Input"
EXE = "gallery-input"


def main() -> None:
  root = Path(__file__).resolve().parent.parent
  subprocess.run(["cargo", "build", "--release", "--example", "input_method"], cwd=root, check=True)
  out = root / "target/release/examples"
  version = next(l.split('"')[1] for l in (root / "Cargo.toml").read_text().splitlines() if l.startswith("version"))
  plist = subprocess.run(
    [out / "input_method", "info-plist", ID, NAME, EXE, version], check=True, capture_output=True, text=True
  ).stdout

  app = out / f"{NAME}.app"
  shutil.rmtree(app, ignore_errors=True)
  (app / "Contents/MacOS").mkdir(parents=True)
  (app / "Contents/Info.plist").write_text(plist)
  shutil.copy2(out / "input_method", app / "Contents/MacOS" / EXE)
  sign = os.environ.get("SIGN", "-")
  subprocess.run(["codesign", "--force", "--options", "runtime", "--sign", sign, app], check=True)
  # The command line too: the input method answers only what is signed as it is.
  subprocess.run(["codesign", "--force", "--options", "runtime", "--sign", sign, out / "input_method"], check=True)
  print(app, file=sys.stderr)


if __name__ == "__main__":
  main()
