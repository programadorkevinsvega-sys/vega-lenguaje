from __future__ import annotations

from pathlib import Path

from audit_accepted_backends_context import (
    COMPILER,
    ROOT,
    SEED,
    backend_output_still_wrong,
    preserve_failure,
    reduce_integer_literals,
    run,
)


def run_scalar_differential(rng, work: Path) -> tuple[int, int]:
    checked = 0
    scalar_differential_cases = 0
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
            minimized = reduce_integer_literals(
                source.read_text(encoding="utf-8"),
                lambda candidate: backend_output_still_wrong(
                    candidate, expected_output, f"scalar-{index}", work
                ),
            )
            preserve_failure(
                f"scalar-{index}", source,
                f"expected={expected_output!r}; C={outputs[0]!r}; ASM={outputs[1]!r}",
                SEED, minimized, mode="backend-differential",
                metadata_extra={"expected_output": expected_output},
            )
            raise SystemExit(
                f"Oráculo/C/ASM divergen en caso {index}, seed={SEED}: "
                f"esperado={expected_output!r}, C={outputs[0]!r}, "
                f"ASM={outputs[1]!r}"
            )
        checked += 1
        scalar_differential_cases += 1

    # Diferencial sobre el CFG escalar que ASM ya soporta: llamadas,
    # ramas, bucles y operaciones checked, con parámetros deterministas.
    for index in range(16):
        value, threshold, iterations = index + 3, index // 2, index % 5 + 1
        result = value * 2 if value > threshold else value - 1
        expected = f"{result}\n" + "".join(f"{step}\n" for step in range(iterations))
        source = work / f"scalar-cfg-{index}.lang"
        source.write_text(
            "fn classify(x: Int) -> Int:\n"
            f"    if x > {threshold}:\n        return x * 2\n"
            "    else:\n        return x - 1\n\n"
            "fn main():\n"
            f"    print(classify({value}))\n"
            "    var i = 0\n"
            f"    while i < {iterations}:\n"
            "        print(i)\n        i = i + 1\n",
            encoding="utf-8",
        )
        outputs = []
        for backend in ("c", "asm"):
            binary = work / f"scalar-cfg-{index}-{backend}"
            run([str(COMPILER), "--build", f"--backend={backend}",
                 "-o", str(binary), str(source)], ROOT)
            outputs.append(run([str(binary)], ROOT))
        if outputs[0] != expected or outputs[1] != expected or outputs[0] != outputs[1]:
            minimized = reduce_integer_literals(
                source.read_text(encoding="utf-8"),
                lambda candidate: backend_output_still_wrong(
                    candidate, expected, f"scalar-cfg-{index}", work
                ),
            )
            preserve_failure(
                f"scalar-cfg-{index}", source,
                f"expected={expected!r}; C={outputs[0]!r}; ASM={outputs[1]!r}",
                SEED, minimized, mode="backend-differential",
                metadata_extra={"expected_output": expected},
            )
            raise SystemExit(f"Divergencia C/ASM en CFG escalar: {source.name}")
        checked += 1
        scalar_differential_cases += 1

    return checked, scalar_differential_cases
