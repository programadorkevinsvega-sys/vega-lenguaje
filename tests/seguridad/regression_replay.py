#!/usr/bin/env python3
"""Reproduce fallos minimizados guardados por regression_store.py."""
from __future__ import annotations

import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
COMPILER = ROOT / "target" / "debug" / "lenguaje"
REGRESSIONS = ROOT / "tests" / "seguridad" / "regresiones"


def invoke(source: str, mode: str, work: Path, label: str) -> tuple[int, bool]:
    path = work / f"{label}.lang"
    path.write_text(source, encoding="utf-8")
    command = [str(COMPILER)]
    if mode:
        command.append(mode)
    command.append(str(path))
    try:
        result = subprocess.run(
            command, cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, timeout=8, check=False,
        )
    except subprocess.TimeoutExpired:
        return 124, True
    crashed = (
        result.returncode < 0 or result.returncode == 101
        or "panicked at" in result.stderr
        or "AddressSanitizer" in result.stderr
        or "UndefinedBehaviorSanitizer" in result.stderr
    )
    return result.returncode, crashed


def main() -> None:
    if not COMPILER.is_file():
        raise SystemExit(f"No existe el compilador: {COMPILER}")
    metadata_files = sorted(REGRESSIONS.glob("*.json"))
    if not metadata_files:
        print("Regresiones minimizadas: 0; sin casos pendientes.")
        return
    count = 0
    with tempfile.TemporaryDirectory(prefix="vega-regression-replay-") as temp:
        work = Path(temp)
        for metadata_path in metadata_files:
            metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
            source_path = REGRESSIONS / metadata["source"]
            source = source_path.read_text(encoding="utf-8")
            digest = hashlib.sha256(source.encode("utf-8")).hexdigest()[:12]
            if digest != metadata["sha256"]:
                raise SystemExit(f"Hash incorrecto en regresión: {metadata_path}")
            mode = metadata["mode"]
            expected = bool(metadata["expected_accept"])
            if not mode:
                parse_status, parse_crashed = invoke(source, "--ast", work, "parse")
                if parse_crashed or parse_status != 0:
                    raise SystemExit(f"Regresión dejó de ser sintácticamente válida: {source_path}")
            status, crashed = invoke(source, mode, work, "replay")
            accepted = status == 0 and not crashed
            if crashed or accepted != expected:
                raise SystemExit(
                    f"Regresión no reproducible: {source_path}; "
                    f"expected_accept={expected}; status={status}; crashed={crashed}"
                )
            count += 1
    print(f"Regresiones minimizadas reproducidas: {count}")


if __name__ == "__main__":
    main()
