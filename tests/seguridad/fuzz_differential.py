#!/usr/bin/env python3
"""Fuzz diferencial determinista para lexer, parser, typeck y checker.

Genera casos desde una gramática pequeña y contrasta el resultado con un
oráculo independiente para esa subgramática. Ante divergencias o crashes,
reduce el programa por eliminación de líneas e imprime el caso mínimo.
"""
from __future__ import annotations

import json
import random
import re
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
COMPILER = ROOT / "target" / "debug" / "lenguaje"
SEED = 0xF022
RNG = random.Random(SEED)


def invoke(source: str, mode: str, work: Path, label: str):
    path = work / f"{label}.lang"
    path.write_text(source, encoding="utf-8")
    command = [str(COMPILER)]
    if mode:
        command.append(mode)
    command.append(str(path))
    try:
        result = subprocess.run(
            command,
            cwd=ROOT,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            timeout=4,
            check=False,
        )
        crashed = (
            result.returncode < 0
            or result.returncode == 101
            or "panicked at" in result.stderr
            or "AddressSanitizer" in result.stderr
            or "UndefinedBehaviorSanitizer" in result.stderr
        )
        return result.returncode, result.stdout, result.stderr, crashed
    except subprocess.TimeoutExpired as error:
        return 124, str(error.stdout or ""), str(error.stderr or ""), True


def mismatch(source: str, mode: str, expected_accept: bool, work: Path, label: str) -> bool:
    if not mode:
        parse_status, _parse_out, _parse_err, parse_crashed = invoke(
            source, "--ast", work, f"{label}-parser"
        )
        if parse_crashed or parse_status != 0:
            return True
    status, _out, _err, crashed = invoke(source, mode, work, label)
    return crashed or ((status == 0) != expected_accept)


def reduce_case(source: str, mode: str, expected_accept: bool, work: Path) -> str:
    lines = source.splitlines(keepends=True)
    granularity = 2
    while len(lines) > 1:
        chunk = max(1, (len(lines) + granularity - 1) // granularity)
        reduced = False
        for start in range(0, len(lines), chunk):
            candidate = lines[:start] + lines[start + chunk :]
            if not candidate:
                continue
            text = "".join(candidate)
            if mismatch(text, mode, expected_accept, work, "reduce"):
                lines = candidate
                granularity = max(2, granularity - 1)
                reduced = True
                break
        if not reduced:
            if granularity >= len(lines):
                break
            granularity = min(len(lines), granularity * 2)
    return "".join(lines)


def save_regression(label: str, mode: str, source: str, stdout: str, stderr: str, expected_accept: bool, expected_tokens: int | None = None) -> None:
    directory = ROOT / "tests" / "seguridad" / "regresiones"
    directory.mkdir(parents=True, exist_ok=True)
    safe_label = re.sub(r"[^a-zA-Z0-9_-]+", "-", label)[:80]
    (directory / f"{safe_label}.lang").write_text(source, encoding="utf-8")
    metadata = {
        "label": label, "mode": mode or "frontend", "seed": SEED,
        "stdout": stdout, "stderr": stderr, "expected_accept": expected_accept,\n        "expected_tokens": expected_tokens,
    }
    (directory / f"{safe_label}.json").write_text(
        json.dumps(metadata, ensure_ascii=False, indent=2) + chr(10),
        encoding="utf-8",
    )


def check(source: str, mode: str, expected_accept: bool, work: Path, label: str) -> None:
    if not mode:
        parse_status, parse_out, parse_err, parse_crashed = invoke(
            source, "--ast", work, f"{label}-parser"
        )
        if parse_crashed or parse_status != 0:
            minimal = reduce_case(source, "--ast", True, work)
            save_regression(label + "-parser", "--ast", minimal, parse_out, parse_err, True)
            print(f"FALLO en precondición sintáctica: {label}")
            print(minimal)
            print(parse_out)
            print(parse_err)
            raise SystemExit(1)
    status, out, err, crashed = invoke(source, mode, work, label)
    if crashed or ((status == 0) != expected_accept):
        minimal = reduce_case(source, mode, expected_accept, work)
        print(f"FALLO diferencial: {label}; mode={mode or 'frontend'}; status={status}; crashed={crashed}")
        save_regression(label, mode, minimal, out, err, expected_accept)
        print("Caso mínimo:")
        print(minimal)
        print("stdout:")
        print(out)
        print("stderr:")
        print(err)
        raise SystemExit(1)


def reference_lex(source: str) -> list[str]:
    pattern = r"[A-Za-z_][A-Za-z0-9_]*|[0-9]+(?:\.[0-9]+)?|==|[-+*=()/,\[\].:]"
    return re.findall(pattern, source)


def lexer_count_mismatch(source: str, work: Path) -> bool:
    status, out, _err, crashed = invoke(source, "--tokens", work, "lexer-reduce")
    return crashed or status != 0 or len(out.splitlines()) != len(reference_lex(source)) + 2


def reduce_lexer(source: str, work: Path) -> str:
    tokens = source.split()
    granularity = 2
    while len(tokens) > 1:
        chunk = max(1, (len(tokens) + granularity - 1) // granularity)
        reduced = False
        for start in range(0, len(tokens), chunk):
            candidate = tokens[:start] + tokens[start + chunk :]
            if candidate and lexer_count_mismatch(" ".join(candidate), work):
                tokens = candidate
                granularity = max(2, granularity - 1)
                reduced = True
                break
        if not reduced:
            if granularity >= len(tokens):
                break
            granularity = min(len(tokens), granularity * 2)
    return " ".join(tokens)


def fuzz_lexer(work: Path) -> int:
    count = 0
    atoms = ["alpha", "beta_2", "17", "0", "3.5", "+", "-", "*", "=", "==", ",", ":", "."]
    for index in range(48):
        tokens = [RNG.choice(atoms) for _ in range(RNG.randint(8, 24))]
        source = " ".join(tokens)
        status, out, err, crashed = invoke(source, "--tokens", work, f"lexer-valid-{index}")
        token_lines = len(out.splitlines())
        expected_tokens = len(reference_lex(source)) + 2  # Newline final y Eof.
        if crashed or status != 0 or token_lines != expected_tokens:
            minimal = reduce_lexer(source, work)
            save_regression(f"lexer-valid-{index}", "lexer-token-count", minimal, out, err, True, len(reference_lex(minimal)) + 2)
            print(f"FALLO diferencial lexer: lexer-valid-{index}")
            print(minimal)
            print(out)
            print(err)
            raise SystemExit(1)
        count += 1

    invalid = ["§", '"cadena sin cerrar', "\x00"]
    for index, source in enumerate(invalid):
        check(source, "--tokens", False, work, f"lexer-invalid-{index}")
        count += 1
    return count


def fuzz_parser(work: Path) -> int:
    count = 0
    for index in range(40):
        functions = []
        for n in range(RNG.randint(1, 5)):
            value = RNG.randint(-1000, 1000)
            functions.append(f"fn f{n}():\n    return {value}\n")
        source = "\n".join(functions)
        check(source, "--ast", True, work, f"parser-valid-{index}")
        count += 1

    invalid = [
        "fn f()\n    return 1\n",
        "fn f():\nreturn 1\n",
        "fn f(:\n    return 1\n",
        "fn f():\n    if true\n        return 1\n",
    ]
    for index, source in enumerate(invalid):
        check(source, "--ast", False, work, f"parser-invalid-{index}")
        count += 1
    return count


def fuzz_typeck(work: Path) -> int:
    count = 0
    for index in range(32):
        a = RNG.randint(-500, 500)
        b = RNG.randint(-500, 500)
        source = (
            f"fn suma{index}(x: Int, y: Int) -> Int:\n"
            f"    return x + y + {a} + {b}\n"
        )
        check(source, "", True, work, f"typeck-valid-{index}")
        count += 1

    for index in range(24):
        source = (
            f"fn error{index}(x: Int) -> Int:\n"
            f"    return \"no es Int {index}\"\n"
        )
        check(source, "", False, work, f"typeck-invalid-{index}")
        count += 1
    return count


def fuzz_checker(work: Path) -> int:
    count = 0
    for index in range(32):
        source = (
            "struct Buffer:\n    value: Int\n"
            "struct Pair:\n    left: Buffer\n    right: Buffer\n"
            f"fn safe{index}(p: own Pair):\n"
            "    left = p.left\n"
            "    print(p.right.value)\n"
        )
        check(source, "", True, work, f"checker-sibling-{index}")
        count += 1

    for index in range(32):
        source = (
            "struct Buffer:\n    value: Int\n"
            "struct Pair:\n    left: Buffer\n    right: Buffer\n"
            f"fn unsafe{index}(p: own Pair):\n"
            "    left = p.left\n"
            "    print(p.left.value)\n"
        )
        check(source, "", False, work, f"checker-use-after-field-move-{index}")
        count += 1
    return count


def main() -> None:
    if not COMPILER.is_file():
        raise SystemExit(f"No existe el compilador: {COMPILER}")
    with tempfile.TemporaryDirectory(prefix="vega-differential-fuzz-") as temp:
        work = Path(temp)
        counts = {
            "lexer": fuzz_lexer(work),
            "parser": fuzz_parser(work),
            "typeck": fuzz_typeck(work),
            "checker": fuzz_checker(work),
        }
    total = sum(counts.values())
    print(
        "Fuzz diferencial: "
        + ", ".join(f"{stage}={count}" for stage, count in counts.items())
        + f"; total={total}; seed={SEED}; reducción=activada"
    )


if __name__ == "__main__":
    main()
