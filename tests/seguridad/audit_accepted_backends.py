#!/usr/bin/env python3
"""Audita programas escalares aceptados y compara C, ASM y un oráculo Python."""
from __future__ import annotations

import random
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
COMPILER = ROOT / "target" / "debug" / "lenguaje"
SEED = 0xC45A


def run(command: list[str], cwd: Path) -> str:
    result = subprocess.run(
        command, cwd=cwd, capture_output=True, text=True,
        timeout=15, check=False,
    )
    if result.returncode:
        raise SystemExit(
            f"Falló {' '.join(command)}\n{result.stdout}\n{result.stderr}"
        )
    return result.stdout


def main() -> None:
    rng = random.Random(SEED)
    checked = 0
    with tempfile.TemporaryDirectory(prefix="vega-backend-audit-") as temp:
        work = Path(temp)
        for index in range(32):
            left = rng.randint(-10000, 10000)
            right = rng.randint(-10000, 10000)
            expected = left + right
            source = work / f"accepted-{index}.lang"
            source.write_text(
                "fn calculate() -> Int:\n"
                f"    return {left} + {right}\n\n"
                "fn main():\n    print(calculate())\n",
                encoding="utf-8",
            )
            outputs = []
            for backend in ("c", "asm"):
                binary = work / f"program-{index}-{backend}"
                run(
                    [str(COMPILER), "--build", f"--backend={backend}",
                     "-o", str(binary), str(source)],
                    ROOT,
                )
                outputs.append(run([str(binary)], ROOT))
            expected_output = f"{expected}\n"
            if outputs[0] != expected_output or outputs[1] != expected_output:
                raise SystemExit(
                    f"Oráculo/C/ASM divergen en caso {index}, seed={SEED}: "
                    f"esperado={expected_output!r}, C={outputs[0]!r}, "
                    f"ASM={outputs[1]!r}"
                )
            checked += 1
    print(f"Auditoría diferencial de aceptados: {checked} programas; seed={SEED}")


if __name__ == "__main__":
    main()
