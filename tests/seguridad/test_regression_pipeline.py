#!/usr/bin/env python3
"""Prueba una divergencia controlada y la reproducción de la regresión promovida."""
from __future__ import annotations

import json
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
COMPILER = ROOT / "target" / "debug" / "lenguaje"
FIXTURE = ROOT / "tests" / "seguridad" / "regresiones" / "promotion-control"


def execute(expected: str, binary: Path) -> bool:
    source = FIXTURE.with_suffix(".lang")
    build = subprocess.run(
        [str(COMPILER), "--build", "--backend=c", "-o", str(binary), str(source)],
        cwd=ROOT, capture_output=True, text=True, timeout=15, check=False,
    )
    if build.returncode:
        return False
    result = subprocess.run(
        [str(binary)], cwd=ROOT, capture_output=True, text=True,
        timeout=10, check=False,
    )
    return result.returncode == 0 and result.stdout == expected


def main() -> None:
    metadata = json.loads(FIXTURE.with_suffix(".json").read_text(encoding="utf-8"))
    with tempfile.TemporaryDirectory(prefix="vega-regression-promotion-") as temp:
        binary = Path(temp) / "controlled"
        # Inyecta una expectativa incorrecta: el verificador debe detectar el fallo.
        if execute("controlled-failure\\n", binary):
            raise SystemExit("El fallo controlado no fue detectado")
        # La expectativa versionada debe reproducir el resultado correcto.
        if not execute(metadata["expected_output"], binary):
            raise SystemExit("La regresión promovida no se reproduce")
    replay = subprocess.run(
        ["python3", "tests/seguridad/replay_regressions.py"],
        cwd=ROOT, capture_output=True, text=True, timeout=60, check=False,
    )
    if replay.returncode:
        raise SystemExit(replay.stdout + replay.stderr)
    print("Promoción controlada: divergencia detectada y regresión Git reproducida.")


if __name__ == "__main__":
    main()
