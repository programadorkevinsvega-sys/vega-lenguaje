#!/usr/bin/env python3
"""Pruebas generativas deterministas del contrato de aliasing de Vega.

No usa dependencias externas. Cada caso se compila con el compilador real:
- aliasing mutable del mismo lugar: debe rechazarse;
- préstamos compartidos repetidos: deben aceptarse;
- lugares independientes con propietarios distintos: deben aceptarse.
La semilla fija hace reproducible cualquier fallo.
"""
from __future__ import annotations

import itertools
import random
import subprocess
import tempfile
from pathlib import Path

from oracle_resources import Oracle, Violation

ROOT = Path(__file__).resolve().parents[2]
COMPILER = ROOT / "target" / "debug" / "lenguaje"
SEED = 0x5E6A


def compile_case(source: str, should_accept: bool, label: str, work: Path) -> None:
    src = work / f"{label}.lang"
    out = work / f"{label}.bin"
    src.write_text(source, encoding="utf-8")
    result = subprocess.run(
        [str(COMPILER), "--build", "-o", str(out), str(src)],
        cwd=ROOT,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        timeout=10,
        check=False,
    )
    accepted = result.returncode == 0
    if accepted != should_accept:
        expectation = "aceptado" if should_accept else "rechazado"
        print(f"ERROR: {label}: debía ser {expectation}")
        print("Programa generado:\\n" + source)
        print(result.stdout)
        print(result.stderr)
        raise SystemExit(1)


def compile_frontend_case(source: str, should_accept: bool, label: str, work: Path) -> None:
    src = work / f"{label}.lang"
    src.write_text(source, encoding="utf-8")
    result = subprocess.run(
        [str(COMPILER), str(src)], cwd=ROOT, capture_output=True,
        text=True, timeout=10, check=False,
    )
    if (result.returncode == 0) != should_accept:
        expectation = "aceptado" if should_accept else "rechazado"
        raise SystemExit(
            f"{label}: debía ser {expectation} en frontend\\n{source}\\n{result.stderr}"
        )


def function(params: list[str]) -> str:
    return "struct Buffer:\n    value: Int\n\nfn target(" + ", ".join(params) + "):\n    return\n\n"


def oracle_mutable_alias() -> bool:
    model = Oracle()
    model.create("same")
    model.borrow_mut("same")
    try:
        model.borrow_mut("same")
    except Violation:
        return False
    return True


def oracle_shared_alias(arity: int) -> bool:
    model = Oracle()
    model.create("same")
    for _ in range(arity):
        model.borrow_shared("same")
    for _ in range(arity):
        model.end_shared("same")
    return True


def oracle_distinct_mutable(arity: int) -> bool:
    model = Oracle()
    for index in range(arity):
        name = f"root-{index}"
        model.create(name)
        model.borrow_mut(name)
    for index in range(arity):
        model.end_mut(f"root-{index}")
    return True


def main() -> None:
    if not COMPILER.is_file():
        raise SystemExit(f"No existe el compilador: {COMPILER}")
    rng = random.Random(SEED)
    generated = 0
    with tempfile.TemporaryDirectory(prefix="vega-security-gen-") as temp:
        work = Path(temp)

        # Duplicar cualquier par de argumentos mutables debe ser rechazado.
        for arity in range(2, 9):
            for left, right in itertools.combinations(range(arity), 2):
                params = [f"p{i}: mut Buffer" for i in range(arity)]
                args = [f"v{i}" for i in range(arity)]
                args[left] = "shared"
                args[right] = "shared"
                source = (
                    function(params)
                    + "fn main():\n"
                    + "    var shared = Buffer(1)\n"
                    + "".join(f"    var v{i} = Buffer({i + 2})\n" for i in range(arity))
                    + f"    target({', '.join(args)})\n"
                )
                compile_case(source, oracle_mutable_alias(), f"alias-mut-{arity}-{left}-{right}", work)
                generated += 1

                indirect = (
                    function(params)
                    + "fn main():\n"
                    + "    var shared = Buffer(1)\n"
                    + "".join(f"    var v{i} = Buffer({i + 2})\n" for i in range(arity))
                    + "    g = target\n"
                    + f"    g({', '.join(args)})\n"
                )
                compile_frontend_case(indirect, oracle_mutable_alias(),
                                      f"alias-mut-indirect-{arity}-{left}-{right}", work)
                generated += 1

        # La llamada indirecta con raíces independientes debe ser válida;
        # así se demuestra que los casos negativos anteriores alcanzan ownership.
        params = ["p0: mut Buffer", "p1: mut Buffer"]
        indirect_safe = (
            function(params)
            + "fn main():\n"
            + "    var v0 = Buffer(1)\n"
            + "    var v1 = Buffer(2)\n"
            + "    g = target\n"
            + "    g(v0, v1)\n"
        )
        compile_frontend_case(indirect_safe, oracle_distinct_mutable(2),
                              "alias-mut-indirect-distinct", work)
        generated += 1

        # Los préstamos de lectura simultáneos no crean alias mutable.
        for arity in range(2, 9):
            params = [f"p{i}: Buffer" for i in range(arity)]
            args = ["shared"] * arity
            source = (
                function(params)
                + "fn main():\n"
                + "    shared = Buffer(1)\n"
                + f"    target({', '.join(args)})\n"
            )
            compile_case(source, oracle_shared_alias(arity), f"alias-read-{arity}", work)
            generated += 1

        # Argumentos mutables con raíces distintas son válidos; permutar el
        # orden detecta dependencias accidentales de la posición del parámetro.
        for arity in range(2, 9):
            order = list(range(arity))
            rng.shuffle(order)
            params = [f"p{i}: mut Buffer" for i in range(arity)]
            args = [f"v{i}" for i in order]
            source = (
                function(params)
                + "fn main():\n"
                + "".join(f"    var v{i} = Buffer({i + 1})\n" for i in range(arity))
                + f"    target({', '.join(args)})\n"
            )
            compile_case(source, oracle_distinct_mutable(arity), f"alias-distinct-{arity}", work)
            generated += 1

    print(f"Pruebas generativas de ownership: {generated} casos; seed={SEED}")


if __name__ == "__main__":
    main()
