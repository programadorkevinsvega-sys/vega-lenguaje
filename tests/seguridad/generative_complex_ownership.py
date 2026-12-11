#!/usr/bin/env python3
"""Generador composicional y determinista de ownership complejo."""
from __future__ import annotations

import random
import subprocess
import tempfile
from pathlib import Path

from ownership_path_oracle import matrix as oracle_matrix, verify as verify_path_model

ROOT = Path(__file__).resolve().parents[2]
COMPILER = ROOT / "target" / "debug" / "lenguaje"
SEED = 0x51A7E
NEGATIVE_TEMPLATES = (
    "campo_movido.lang", "alias_mutable.lang",
    "iteracion_mutacion_lista.lang", "mover_prestamo.lang",
    "movimiento_condicional.lang",
)
POSITIVE_TEMPLATES = (
    "movimiento_parcial_campos.lang", "prestamos_lectura.lang",
    "colecciones_limites.lang",
)


def invoke(source: str, label: str, work: Path) -> subprocess.CompletedProcess[str]:
    path, binary = work / f"{label}.lang", work / f"{label}.bin"
    path.write_text(source, encoding="utf-8")
    try:
        return subprocess.run(
            [str(COMPILER), "--build", "-o", str(binary), str(path)],
            cwd=ROOT, capture_output=True, text=True, timeout=12, check=False,
        )
    except subprocess.TimeoutExpired as error:
        raise SystemExit(f"TIMEOUT en {label}: {error}") from error


def check(source: str, accepted: bool, label: str, work: Path,
          expected_output: str | None = None, model: list[tuple] | None = None) -> None:
    if model is not None:
        verify_path_model(model, accepted, label)
    result = invoke(source, label, work)
    actual = result.returncode == 0
    if actual != accepted:
        raise SystemExit(
            f"{label}: esperado accepted={accepted}, status={result.returncode}\n"
            f"{source}\n{result.stdout}\n{result.stderr}"
        )
    if accepted and expected_output is not None:
        binary = work / f"{label}.bin"
        run = subprocess.run([str(binary)], cwd=ROOT, capture_output=True,
                             text=True, timeout=8, check=False)
        if run.returncode or run.stdout != expected_output:
            raise SystemExit(
                f"Oráculo de ejecución {label}: status={run.returncode}, "
                f"stdout={run.stdout!r}, esperado={expected_output!r}\n{run.stderr}"
            )


def nested_struct(depth: int, bad: bool) -> str:
    lines = ["struct Leaf:", "    value: String"]
    for level in range(depth):
        child = "Leaf" if level == 0 else f"Node{level}"
        lines += [f"struct Node{level + 1}:", f"    child: {child}",
                  f"    sibling: {child}"]
    root = f"Node{depth}"
    value = "Leaf(\"inner\")"
    for level in range(1, depth + 1):
        value = f"Node{level}({value}, {value})"
    target = "tree.child"
    for _ in range(depth - 1):
        target += ".child"
    lines += ["fn main():", f"    var tree = {value}",
              f"    moved = {target}"]
    if bad:
        lines += [f"    print({target}.value)"]
    else:
        sibling = target.rsplit(".", 1)[0] + ".sibling"
        lines += [f"    print({sibling}.value)",
                  "    print(moved.value)"]
    return "\n".join(lines) + "\n"


def nested_collection(depth: int, bad: bool) -> str:
    # Nested owner layers are explicit structs around a real List[String].
    lines = ["struct Bucket:", "    items: List[String]"]
    for level in range(depth):
        child = "Bucket" if level == 0 else f"Layer{level}"
        lines += [f"struct Layer{level + 1}:", f"    inner: {child}"]
    value = 'Bucket(["one", "two"])'
    for level in range(1, depth + 1):
        value = f"Layer{level}({value})"
    path = "root"
    for _ in range(depth):
        path += ".inner"
    lines += ["fn main():", f"    var root = {value}",
              f"    moved = {path}.items"]
    if bad:
        lines += [f"    print({path}.items.len())"]
    else:
        lines += [f"    print(moved.len())"]
    return "\n".join(lines) + "\n"



def nested_loan(bad: bool) -> str:
    call = "pair.left.value, pair.left.value" if bad else \
           "pair.left.value, pair.right.value"
    return "\n".join([
        "struct Cell:", "    value: String",
        "struct Pair:", "    left: Cell", "    right: Cell",
        "fn mutate(a: mut String, b: mut String):",
        '    a = "first"', '    b = "second"',
        "fn main():",
        '    var pair = Pair(Cell("left"), Cell("right"))',
        f"    mutate({call})",
        "    print(pair.right.value)",
    ]) + "\n"


def oracle_model(kind: str, accepted: bool) -> list[tuple]:
    """Independent ownership trace paired with each generated Vega family."""
    models = {
        "field_move": [("init", "field"), ("move", "field", "destination"),
                       ("read", "field")],
        "partial_fields": [("init", "left"), ("init", "right"),
                           ("move", "left", "taken"), ("read", "right"),
                           ("read", "taken")],
        "mutable_alias": [("init", "field"), ("borrow", "first", "field", "mut"),
                          ("borrow", "second", "field", "mut")],
        "shared_loans": [("init", "field"), ("borrow", "one", "field", "read"),
                         ("borrow", "two", "field", "read"), ("read", "field"),
                         ("end", "one"), ("end", "two")],
        "move_while_borrowed": [("init", "field"),
                                ("borrow", "view", "field", "read"),
                                ("move", "field", "taken")],
        "conditional_move": [("init", "field"),
                             ("branch", [[("move", "field", "taken")], []]),
                             ("read", "field")],
        "loop_mutation": [("init", "collection"),
                          ("borrow", "iteration", "collection", "read"),
                          ("write", "collection")],
        "collection_move": [("init", "collection"),
                            ("move", "collection", "taken"),
                            ("read", "collection")],
        "collection_owner": [("init", "collection"),
                             ("move", "collection", "taken"),
                             ("read", "taken"), ("drop", "taken")],
        "disjoint_mut": [("init", "left"), ("init", "right"),
                         ("borrow", "a", "left", "mut"),
                         ("borrow", "b", "right", "mut"),
                         ("end", "a"), ("end", "b"),
                         ("write", "left"), ("write", "right")],
        "same_mut": [("init", "field"), ("borrow", "a", "field", "mut"),
                     ("borrow", "b", "field", "mut")],
    }
    return models[kind]


def fixture_model(name: str) -> str:
    return {
        "campo_movido.lang": "field_move",
        "alias_mutable.lang": "mutable_alias",
        "iteracion_mutacion_lista.lang": "loop_mutation",
        "mover_prestamo.lang": "move_while_borrowed",
        "movimiento_condicional.lang": "conditional_move",
        "movimiento_parcial_campos.lang": "partial_fields",
        "prestamos_lectura.lang": "shared_loans",
        "colecciones_limites.lang": "collection_owner",
    }[name]

def main() -> None:
    if not COMPILER.is_file():
        raise SystemExit(f"No existe el compilador: {COMPILER}")
    rng = random.Random(SEED)
    path_counts = oracle_matrix()
    if path_counts["loop_repeated_read"] < 4 or path_counts["early_return_cleanup"] < 2:
        raise SystemExit(f"Oráculo no exploró suficientes caminos: {path_counts}")
    print(f"Oráculo independiente de caminos: {path_counts}")
    counts = {"fixture_negative": 0, "fixture_positive": 0,
              "nested_negative": 0, "nested_positive": 0}
    with tempfile.TemporaryDirectory(prefix="vega-complex-ownership-") as temp:
        work = Path(temp)
        for index, name in enumerate(NEGATIVE_TEMPLATES):
            source = (ROOT / "tests/seguridad/negativos" / name).read_text(encoding="utf-8")
            for variant in range(3):
                # Sufijo determinista, evitando colisiones entre declaraciones.
                suffix = f"n{index}_{variant}_{rng.randrange(1_000_000):06d}"
                import re
                renamed = re.sub(r"\b([A-Za-z_][A-Za-z0-9_]*)\b",
                                 lambda m: m.group(1) + "_" + suffix
                                 if m.group(1) in {"Buffer", "Pair", "modificar",
                                                  "texto", "pair", "left", "right",
                                                  "xs", "value", "a", "b"}
                                 else m.group(1), source)
                check(renamed, False, f"fixture-neg-{index}-{variant}", work,
                      model=oracle_model(fixture_model(name), False))
                counts["fixture_negative"] += 1
        for index, name in enumerate(POSITIVE_TEMPLATES):
            source = (ROOT / "tests/seguridad/positivos" / name).read_text(encoding="utf-8")
            for variant in range(2):
                suffix = f"p{index}_{variant}_{rng.randrange(1_000_000):06d}"
                import re
                renamed = re.sub(r"\b([A-Za-z_][A-Za-z0-9_]*)\b",
                                 lambda m: m.group(1) + "_" + suffix
                                 if m.group(1) in {"Buffer", "Pair", "take", "texto",
                                                  "left", "right", "xs", "second"}
                                 else m.group(1), source)
                check(renamed, True, f"fixture-pos-{index}-{variant}", work,
                      model=oracle_model(fixture_model(name), True))
                counts["fixture_positive"] += 1
        for bad in (False, True):
            check(nested_loan(bad), not bad,
                  f"nested-loan-{'bad' if bad else 'ok'}", work,
                  model=oracle_model("same_mut" if bad else "disjoint_mut", not bad))
            counts["nested_negative" if bad else "nested_positive"] += 1
        for depth in (1, 2, 3):
            for bad in (False, True):
                check(nested_struct(depth, bad), not bad,
                      f"nested-struct-{depth}-{'bad' if bad else 'ok'}", work,
                      model=oracle_model("field_move" if bad else "partial_fields", not bad))
                counts["nested_negative" if bad else "nested_positive"] += 1
            # List ownership is nested inside successively wrapped structs.
            for bad in (False, True):
                check(nested_collection(depth, bad), not bad,
                      f"nested-list-{depth}-{'bad' if bad else 'ok'}", work,
                      model=oracle_model("collection_move" if bad else "collection_owner", not bad))
                counts["nested_negative" if bad else "nested_positive"] += 1
    total = sum(counts.values())
    print(f"Generación composicional ownership: {counts}; total={total}; seed={SEED}")


if __name__ == "__main__":
    main()
