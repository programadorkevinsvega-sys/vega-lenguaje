#!/usr/bin/env python3
"""Reproduce el corpus completo, incluidas las regresiones estructurales."""
from __future__ import annotations
import subprocess
import sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]
def main() -> None:
    result = subprocess.run([sys.executable, str(ROOT / "tests/seguridad/replay_regressions.py")],
        cwd=ROOT, capture_output=True, text=True, timeout=90, check=False)
    if result.stdout: print(result.stdout, end="")
    if result.stderr: print(result.stderr, end="", file=sys.stderr)
    if result.returncode: raise SystemExit(result.returncode)
if __name__ == "__main__": main()
