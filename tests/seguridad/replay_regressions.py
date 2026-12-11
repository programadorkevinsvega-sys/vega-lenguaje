#!/usr/bin/env python3
"""Reejecuta los casos mínimos promovidos al corpus de regresiones."""
from __future__ import annotations

import json
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
COMPILER = ROOT / "target" / "debug" / "lenguaje"
CORPUS = ROOT / "tests" / "seguridad" / "regresiones"


def main() -> None:
    metadata_files = sorted(CORPUS.glob("*.json")) if CORPUS.exists() else []
    for metadata_file in metadata_files:
        metadata = json.loads(metadata_file.read_text(encoding="utf-8"))
        source = metadata_file.with_suffix(".lang")
        if not source.is_file():
            raise SystemExit(f"Regresión sin fuente: {source}")
        command = [str(COMPILER)]
        mode = metadata["mode"]
        if mode == "lexer-token-count":
            command.extend(["--tokens", str(source)])
        elif mode in ("backend-audit", "backend-output"):
            binary = Path(tempfile.gettempdir()) / f"{metadata_file.stem}.replay"
            backend = metadata.get("backend", "c")
            command.extend(["--build", f"--backend={backend}", "-o", str(binary), str(source)])
        else:
            if mode != "frontend":
                command.append(mode)
            command.append(str(source))
        result = subprocess.run(
            command, cwd=ROOT, capture_output=True, text=True,
            timeout=10, check=False,
        )
        if mode == "lexer-token-count":
            valid = (result.returncode == 0 and
                     len(result.stdout.splitlines()) == metadata["expected_tokens"])
        elif mode == "backend-output":
            execution = subprocess.run(
                [str(Path(tempfile.gettempdir()) / f"{metadata_file.stem}.replay")],
                cwd=ROOT, capture_output=True, text=True, timeout=10, check=False,
            ) if result.returncode == 0 else None
            valid = (execution is not None and execution.returncode == 0
                     and execution.stdout == metadata["expected_output"])
        else:
            valid = (result.returncode == 0) == metadata.get("expected_accept", True)
        if not valid:
            raise SystemExit(f"Regresión reabierta: {metadata_file.name}")
    print(f"Regresiones permanentes reproducidas: {len(metadata_files)}")


if __name__ == "__main__":
    main()
