#!/usr/bin/env python3
"""Generación determinista de negativos complejos desde regresiones válidas.

Las plantillas son fixtures mantenidos por humanos. Solo se renombran símbolos
de forma consistente; el compilador real decide aceptación/rechazo.
"""
from __future__ import annotations

import random
import re
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
COMPILER = ROOT / "target" / "debug" / "lenguaje"
SEED = 0xC011EC7
NEGATIVE_TEMPLATES = (
    "campo_movido.lang",
    "alias_mutable.lang",
    "iteracion_mutacion_lista.lang",
    "mover_prestamo.lang",
    "movimiento_condicional.lang",
)
POSITIVE_TEMPLATES = (
    "movimiento_parcial_campos.lang",
    "prestamos_lectura.lang",
    "colecciones_limites.lang",
)


def rename_symbols(source: str, suffix: str) -> str:
    names = ("Buffer", "Pair", "modificar", "texto", "pair", "left", "right",
             "xs", "value", "a", "b")
    for name in names:
        source = re.sub(rf"\\b{re.escape(name)}\\b", f"{name}_{suffix}", source)
    return source


def compile_case(source: str, should_accept: bool, label: str, work: Path) -> None:
    src = work / f"{label}.lang"
    out = work / f"{label}.bin"
    src.write_text(source, encoding="utf-8")
    try:
        result = subprocess.run(
            [str(COMPILER), "--build", "-o", str(out), str(src)],
            cwd=ROOT, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            text=True, timeout=12, check=False,
        )
    except subprocess.TimeoutExpired as error:
        raise SystemExit(f"TIMEOUT en {label}: {error}") from error
    accepted = result.returncode == 0
    if accepted != should_accept:
        expected = "aceptado" if should_accept else "rechazado"
        print(f"ERROR {label}: debía ser {expected}; status={result.returncode}")
        print(source)
        print(result.stdout)
        print(result.stderr)
        raise SystemExit(1)


def main() -> None:
    if not COMPILER.is_file():
        raise SystemExit(f"No existe el compilador: {COMPILER}")
    rng = random.Random(SEED)
    generated = {"negative": 0, "positive": 0}
    with tempfile.TemporaryDirectory(prefix="vega-complex-ownership-") as temp:
        work = Path(temp)
        for index, name in enumerate(NEGATIVE_TEMPLATES):
            template = ROOT / "tests/seguridad/negativos" / name
            if not template.is_file():
                raise SystemExit(f"Falta plantilla negativa: {template}")
            base = template.read_text(encoding="utf-8")
            for variant in range(5):
                suffix = f"n{index}_{variant}_{rng.randrange(1_000_000):06d}"
                compile_case(rename_symbols(base, suffix), False,
                             f"negative-{index}-{variant}", work)
                generated["negative"] += 1
        for index, name in enumerate(POSITIVE_TEMPLATES):
            template = ROOT / "tests/seguridad/positivos" / name
            if not template.is_file():
                raise SystemExit(f"Falta plantilla positiva: {template}")
            base = template.read_text(encoding="utf-8")
            for variant in range(3):
                suffix = f"p{index}_{variant}_{rng.randrange(1_000_000):06d}"
                compile_case(rename_symbols(base, suffix), True,
                             f"positive-{index}-{variant}", work)
                generated["positive"] += 1
    total = sum(generated.values())
    print(
        "Generación compleja de ownership: "
        f"negativos={generated['negative']}, positivos={generated['positive']}, "
        f"total={total}, seed={SEED}"
    )


if __name__ == "__main__":
    main()
