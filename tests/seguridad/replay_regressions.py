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
        elif mode in ("backend-audit", "backend-output", "backend-differential"):
            binary = Path(tempfile.gettempdir()) / f"{metadata_file.stem}.replay"
            backend = "c" if mode == "backend-differential" else metadata.get("backend", "c")
            command.extend(["--build", f"--backend={backend}", "-o", str(binary), str(source)])
        elif mode == "sanitizer":
            command.extend(["--emit-c", str(source)])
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
        elif mode in ("backend-output", "backend-differential"):
            binary = Path(tempfile.gettempdir()) / f"{metadata_file.stem}.replay"
            execution = subprocess.run(
                [str(binary)], cwd=ROOT, capture_output=True,
                text=True, timeout=10, check=False,
            ) if result.returncode == 0 else None
            valid = (execution is not None and execution.returncode == 0
                     and execution.stdout == metadata["expected_output"])
            if mode == "backend-differential" and valid:
                asm_binary = binary.with_name(binary.name + "-asm")
                asm_build = subprocess.run(
                    [str(COMPILER), "--build", "--backend=asm", "-o",
                     str(asm_binary), str(source)],
                    cwd=ROOT, capture_output=True, text=True, timeout=10, check=False,
                )
                asm_run = subprocess.run(
                    [str(asm_binary)], cwd=ROOT, capture_output=True,
                    text=True, timeout=10, check=False,
                ) if asm_build.returncode == 0 else None
                valid = (asm_run is not None and asm_run.returncode == 0
                         and asm_run.stdout == metadata["expected_output"])
        elif mode == "sanitizer":
            generated = Path(tempfile.gettempdir()) / f"{metadata_file.stem}.sanitized.c"
            binary = generated.with_suffix("")
            generated.write_text(result.stdout, encoding="utf-8") if result.returncode == 0 else None
            build = subprocess.run(
                ["cc", "-std=gnu11", "-Wall", "-Wextra", "-Werror",
                 "-fsanitize=address,undefined", "-fno-omit-frame-pointer",
                 str(generated), "-o", str(binary)],
                cwd=ROOT, capture_output=True, text=True, timeout=30, check=False,
            ) if result.returncode == 0 else None
            execution = subprocess.run(
                [str(binary)], cwd=ROOT, capture_output=True,
                text=True, timeout=20, check=False,
            ) if build is not None and build.returncode == 0 else None
            valid = execution is not None and execution.returncode == 0
        else:
            valid = (result.returncode == 0) == metadata.get("expected_accept", True)
        if not valid:
            raise SystemExit(f"Regresión reabierta: {metadata_file.name}")
    print(f"Regresiones permanentes reproducidas: {len(metadata_files)}")


if __name__ == "__main__":
    main()
