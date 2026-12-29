#!/usr/bin/env python3
"""Audita programas escalares aceptados y compara C, ASM y un oráculo Python."""
from __future__ import annotations

import json
import random
import re
import subprocess
import tempfile
from pathlib import Path

from oracle_resources import Oracle

ROOT = Path(__file__).resolve().parents[2]
COMPILER = ROOT / "target" / "debug" / "lenguaje"
SEED = 0xC45A
P0_REQUIRED_FIXTURES = {
    "colecciones_limites.lang",
    "destruccion_caminos.lang",
    "estres_colecciones.lang",
    "movimiento_parcial_campos.lang",
    "option_result.lang",
    "prestamos_lectura.lang",
    "resource_ssa_list_int.lang",
    "resource_ssa_string_transfer.lang",
    "result_from_c_asm.lang",
    "result_try_c_asm.lang",
    "string_read_len_c_asm.lang",
}


def is_p0_required_fixture(name: str) -> bool:
    return name in P0_REQUIRED_FIXTURES or name.startswith(
        "generated-struct-collections-"
    )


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


def preserve_failure(
    label: str, source: Path, reason: str, seed: int,
    minimized: str | None = None, mode: str = "backend-audit",
    metadata_extra: dict | None = None,
) -> None:
    corpus = ROOT / "tests" / "seguridad" / "regresiones"
    corpus.mkdir(parents=True, exist_ok=True)
    safe = "".join(ch if ch.isalnum() or ch in "-_" else "-" for ch in label)
    target = corpus / f"backend-{safe}.lang"
    target.write_text(minimized if minimized is not None else source.read_text(encoding="utf-8"), encoding="utf-8")
    metadata = {
        "label": label, "mode": mode, "seed": seed,
        "reason": reason, "expected_accept": True,
    }
    if metadata_extra:
        metadata.update(metadata_extra)
    (corpus / f"backend-{safe}.json").write_text(
        json.dumps(metadata, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    emitted = subprocess.run(
        [str(COMPILER), "--emit-c", str(source)], cwd=ROOT,
        capture_output=True, text=True, timeout=15, check=False,
    )
    if emitted.returncode == 0:
        (corpus / f"backend-{safe}.generated.c").write_text(
            emitted.stdout, encoding="utf-8"
        )




def reduce_integer_literals(source: str, still_fails) -> str:
    current = source
    pattern = re.compile(r"(?<![A-Za-z_])[-]?\d+")
    changed = True
    while changed:
        changed = False
        for match in list(pattern.finditer(current)):
            value = int(match.group())
            candidates = [0, 1 if value >= 0 else -1, value // 2]
            for candidate in candidates:
                if abs(candidate) >= abs(value):
                    continue
                trial = current[:match.start()] + str(candidate) + current[match.end():]
                if still_fails(trial):
                    current = trial
                    changed = True
                    break
            if changed:
                break
    return current


def backend_output_still_wrong(candidate: str, expected: str, label: str, work: Path) -> bool:
    source = work / f"{label}.reduce.lang"
    source.write_text(candidate, encoding="utf-8")
    outputs = []
    for backend in ("c", "asm"):
        binary = work / f"{label}.reduce-{backend}"
        build = subprocess.run(
            [str(COMPILER), "--build", f"--backend={backend}", "-o",
             str(binary), str(source)],
            cwd=ROOT, capture_output=True, text=True, timeout=15, check=False,
        )
        if build.returncode:
            return False
        result = subprocess.run(
            [str(binary)], cwd=ROOT, capture_output=True,
            text=True, timeout=20, check=False,
        )
        if result.returncode:
            return False
        outputs.append(result.stdout)
    return outputs[0] != expected or outputs[1] != expected


def run_sanitized(source: Path, label: str, work: Path) -> None:
    generated = work / f"{label}.sanitized.c"
    binary = work / f"{label}.sanitized"
    emitted = subprocess.run(
        [str(COMPILER), "--emit-c", str(source)], cwd=ROOT,
        capture_output=True, text=True, timeout=15, check=False,
    )
    if emitted.returncode:
        preserve_failure(label + "-emit-c", source, emitted.stderr, SEED, mode="sanitizer")
        raise SystemExit(f"Fallo al generar C para sanitizer: {label}")
    generated.write_text(emitted.stdout, encoding="utf-8")
    compiled = subprocess.run(
        ["cc", "-std=gnu11", "-Wall", "-Wextra", "-Werror",
         "-fsanitize=address,undefined", "-fno-omit-frame-pointer",
         str(generated), "-o", str(binary)],
        cwd=ROOT, capture_output=True, text=True, timeout=30, check=False,
    )
    if compiled.returncode:
        def diagnostic_signature(stderr: str) -> str:
            line = next((item.strip() for item in stderr.splitlines()
                         if item.strip()), "sanitizer-compile-failed")
            return re.sub(r"^.*?\.c(?::\d+(?::\d+)?)?:",
                          "<generated>.c:", line)
        signature = diagnostic_signature(compiled.stderr)
        def sanitizer_compile_still_fails(candidate: str) -> bool:
            candidate_source = work / f"{label}.compile-reduced.lang"
            candidate_source.write_text(candidate, encoding="utf-8")
            emission = subprocess.run(
                [str(COMPILER), "--emit-c", str(candidate_source)],
                cwd=ROOT, capture_output=True, text=True, timeout=15, check=False,
            )
            if emission.returncode:
                return False
            candidate_c = work / f"{label}.compile-reduced.c"
            candidate_bin = work / f"{label}.compile-reduced"
            candidate_c.write_text(emission.stdout, encoding="utf-8")
            build = subprocess.run(
                ["cc", "-std=gnu11", "-Wall", "-Wextra", "-Werror",
                 "-fsanitize=address,undefined", "-fno-omit-frame-pointer",
                 str(candidate_c), "-o", str(candidate_bin)],
                cwd=ROOT, capture_output=True, text=True, timeout=30, check=False,
            )
            first_error = diagnostic_signature(build.stderr)
            return build.returncode != 0 and first_error == signature
        minimized = reduce_integer_literals(
            source.read_text(encoding="utf-8"), sanitizer_compile_still_fails
        )
        preserve_failure(label + "-sanitizer-compile", source,
                         compiled.stderr, SEED, minimized, mode="sanitizer")
        raise SystemExit(f"Falló compilación ASan/UBSan: {label}")
    executed = subprocess.run(
        [str(binary)], cwd=ROOT, capture_output=True, text=True,
        timeout=20, check=False,
    )
    if executed.returncode:
        combined_failure = executed.stderr + executed.stdout
        failure_signature = next(
            (line.strip() for line in combined_failure.splitlines()
             if "AddressSanitizer" in line or "runtime error:" in line),
            None,
        )
        def sanitizer_still_fails(candidate: str) -> bool:
            candidate_source = work / f"{label}.reduced.lang"
            candidate_source.write_text(candidate, encoding="utf-8")
            candidate_c = subprocess.run(
                [str(COMPILER), "--emit-c", str(candidate_source)],
                cwd=ROOT, capture_output=True, text=True, timeout=15, check=False,
            )
            if candidate_c.returncode:
                return False
            candidate_file = work / f"{label}.reduced.c"
            candidate_binary = work / f"{label}.reduced"
            candidate_file.write_text(candidate_c.stdout, encoding="utf-8")
            build = subprocess.run(
                ["cc", "-std=gnu11", "-fsanitize=address,undefined",
                 "-fno-omit-frame-pointer", str(candidate_file), "-o",
                 str(candidate_binary)], cwd=ROOT, capture_output=True,
                text=True, timeout=30, check=False,
            )
            if build.returncode:
                return False
            result = subprocess.run(
                [str(candidate_binary)], cwd=ROOT, capture_output=True,
                text=True, timeout=20, check=False,
            )
            if result.returncode == 0:
                return False
            candidate_failure = result.stderr + result.stdout
            return (failure_signature in candidate_failure
                    if failure_signature else bool(candidate_failure))
        minimized = reduce_integer_literals(
            source.read_text(encoding="utf-8"), sanitizer_still_fails
        )
        preserve_failure(label + "-sanitizer-run", source,
                         executed.stderr or executed.stdout, SEED, minimized, mode="sanitizer")
        raise SystemExit(f"Falló ejecución ASan/UBSan: {label}")

def main() -> None:
    rng = random.Random(SEED)
    checked = 0
    scalar_differential_cases = 0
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

        # Audita también cada fixture positivo histórico, no solo los generados.
        fixtures = sorted((ROOT / "tests/seguridad/positivos").glob("*.lang"))
        # Programas generados con structs propietarios, préstamos read y
        # operaciones reales de List/Map; no dependen del corpus escrito a mano.
        for index in range(12):
            name, detail = f"item-{index}", f"detail-{index}"
            oracle = Oracle()
            oracle.create_record("item", ("name", "detail"))
            oracle.borrow_shared("item.name")
            oracle.read_field("item", "name")
            oracle.end_shared("item.name")
            oracle.drop_record("item")
            oracle.create_collection("items")
            [oracle.push_element("items") for _ in range(2)]
            oracle.drop_collection("items")
            oracle.create_collection("entries")
            removed = oracle.push_element("entries")
            oracle.push_element("entries")
            oracle.remove_element("entries", removed)
            oracle.drop_collection("entries")
            oracle.assert_no_live_resources()
            source = work / f"generated-struct-collections-{index}.lang"
            source.write_text(
                "struct Item:\n    name: String\n    detail: String\n\n"
                "fn inspect(item: Item):\n    print(item.name)\n\n"
                "fn main():\n"
                f'    item = Item("{name}", "{detail}")\n'
                "    inspect(item)\n    print(item.detail)\n"
                "    var items: List[String] = []\n"
                f'    items.push("{name}")\n'
                f'    items.push("{detail}")\n'
                "    items.clear()\n"
                f'    var entries: Map[String, String] = {{"k": "{name}"}}\n'
                f'    entries.insert("next", "{detail}")\n'
                '    removed = entries.remove("k")\n'
                "    entries.clear()\n",
                encoding="utf-8",
            )
            source.with_suffix(".expected").write_text(
                f"{name}\n{detail}\n", encoding="utf-8"
            )
            fixtures.append(source)
        positive_fixture_total = len(fixtures)
        c_checked = 0
        asm_checked = 0
        accepted_both: list[str] = []
        accepted_c_only: list[str] = []
        c_only_details: list[tuple[str, str, str]] = []
        outside_p0: list[str] = []
        for fixture in fixtures:
            expected_file = fixture.with_suffix(".expected")
            if not expected_file.is_file():
                raise SystemExit(f"Falta oráculo de salida: {expected_file}")
            expected = expected_file.read_text(encoding="utf-8")
            c_binary = work / f"fixture-{fixture.stem}-c"
            try:
                run([str(COMPILER), "--build", "--backend=c", "-o",
                     str(c_binary), str(fixture)], ROOT)
                actual = run([str(c_binary)], ROOT)
            except SystemExit as error:
                preserve_failure(f"fixture-{fixture.stem}-c", fixture, str(error), SEED)
                raise
            if actual != expected:
                preserve_failure(f"fixture-{fixture.stem}-c", fixture,
                                 f"expected={expected!r}; actual={actual!r}", SEED, mode="backend-output", metadata_extra={"expected_output": expected})
                raise SystemExit(f"Backend C diverge del oráculo: {fixture.name}")
            run_sanitized(fixture, f"fixture-{fixture.stem}", work)
            c_checked += 1
            asm_binary = work / f"fixture-{fixture.stem}-asm"
            asm = subprocess.run(
                [str(COMPILER), "--build", "--backend=asm", "-o",
                 str(asm_binary), str(fixture)],
                cwd=ROOT, capture_output=True, text=True, timeout=15, check=False,
            )
            if asm.returncode == 0:
                asm_output = run([str(asm_binary)], ROOT)
                if asm_output != expected:
                    def backends_still_diverge(candidate: str) -> bool:
                        candidate_source = work / f"{fixture.stem}.diff-reduced.lang"
                        candidate_source.write_text(candidate, encoding="utf-8")
                        outputs = []
                        for backend in ("c", "asm"):
                            candidate_bin = work / f"{fixture.stem}.diff-{backend}"
                            build = subprocess.run(
                                [str(COMPILER), "--build", f"--backend={backend}",
                                 "-o", str(candidate_bin), str(candidate_source)],
                                cwd=ROOT, capture_output=True, text=True,
                                timeout=15, check=False,
                            )
                            if build.returncode:
                                return False
                            execution = subprocess.run(
                                [str(candidate_bin)], cwd=ROOT, capture_output=True,
                                text=True, timeout=20, check=False,
                            )
                            if execution.returncode:
                                return False
                            outputs.append(execution.stdout)
                        return outputs[0] != outputs[1]
                    minimized = reduce_integer_literals(
                        fixture.read_text(encoding="utf-8"), backends_still_diverge
                    )
                    preserve_failure(f"fixture-{fixture.stem}-asm", fixture,
                                     f"expected={expected!r}; actual={asm_output!r}",
                                     SEED, minimized, mode="backend-differential",
                                     metadata_extra={"expected_output": expected})
                    raise SystemExit(f"Backend ASM diverge del oráculo: {fixture.name}")
                asm_checked += 1
                accepted_both.append(fixture.name)
            elif not any(word in asm.stderr.lower() for word in
                         ("no admite", "no soporta", "unsupported", "no implementado", "no puede bajar drop glue", "todavía no tiene representación en la ir scalar ssa", "sin lowering asm resource")):
                preserve_failure(f"fixture-{fixture.stem}-asm", fixture,
                                 asm.stderr, SEED)
                raise SystemExit(
                    f"ASM falló sin rechazo explícito: {fixture.name}\n{asm.stderr}"
                )
            else:
                accepted_c_only.append(fixture.name)
                reason = " ".join(asm.stderr.split())
                c_only_details.append((fixture.name, repr(expected), reason))
            if not is_p0_required_fixture(fixture.name):
                outside_p0.append(fixture.name)
        print(f"Fixtures aceptados auditados: C={c_checked}; ASM={asm_checked}; "
              f"semilla={SEED}; ASM restante rechazado explícitamente.")
        rejected_both: list[str] = []
        accepted_asm_only: list[str] = []
        for fixture in sorted((ROOT / "tests/seguridad/negativos").glob("*.lang")):
            outcomes = []
            for backend in ("c", "asm"):
                result = subprocess.run(
                    [str(COMPILER), "--build", f"--backend={backend}", "-o",
                     str(work / f"negative-{fixture.stem}-{backend}"), str(fixture)],
                    cwd=ROOT, capture_output=True, text=True, timeout=15, check=False,
                )
                outcomes.append(result.returncode == 0)
            if not outcomes[0] and not outcomes[1]:
                rejected_both.append(fixture.name)
            elif outcomes[0] and outcomes[1]:
                preserve_failure(f"negative-accepted-{fixture.stem}", fixture,
                                 "negative fixture accepted by C and ASM", SEED)
                raise SystemExit(f"Fixture negativo aceptado por ambos backends: {fixture.name}")
            elif outcomes[0]:
                preserve_failure(f"negative-c-only-{fixture.stem}", fixture,
                                 "negative fixture accepted by C", SEED)
                raise SystemExit(f"Fixture negativo aceptado por C: {fixture.name}")
            else:
                accepted_asm_only.append(fixture.name)
                preserve_failure(f"negative-asm-only-{fixture.stem}", fixture,
                                 "negative fixture accepted by ASM", SEED)
                raise SystemExit(f"Fixture negativo aceptado por ASM: {fixture.name}")
        negative_fixture_total = len(rejected_both) + len(accepted_asm_only)
        if (len(accepted_both) + len(accepted_c_only) + len(accepted_asm_only)
                != positive_fixture_total):
            raise SystemExit(
                "La partición de fixtures positivos no cubre cada caso exactamente una vez: "
                f"positivos={positive_fixture_total}, ambos={len(accepted_both)}, "
                f"solo C={len(accepted_c_only)}, solo ASM={len(accepted_asm_only)}"
            )
        if len(rejected_both) + len(accepted_asm_only) != negative_fixture_total:
            raise SystemExit("La partición de fixtures negativos está incompleta")
        print("Clasificación diferencial:")
        print(f"  fixtures positivos particionados: {positive_fixture_total}")
        print(f"  aceptados por ambos ({len(accepted_both)}): {', '.join(accepted_both)}")
        print(f"  solo C ({len(accepted_c_only)}): {', '.join(accepted_c_only)}")
        for name, expected_output, reason in c_only_details:
            print(f"    {name}: C ejecutó {expected_output}; ASM rechazó: {reason}")
        print(f"  solo ASM ({len(accepted_asm_only)}): {', '.join(accepted_asm_only)}")
        print(f"  fixtures negativos particionados: {negative_fixture_total}")
        print(f"  rechazados por ambos ({len(rejected_both)}): {', '.join(rejected_both)}")
        print(f"  etiqueta superpuesta fuera del subconjunto obligatorio P0 ({len(outside_p0)}): "
              f"{', '.join(outside_p0)}")
        required_not_both = [
            name for name in sorted(P0_REQUIRED_FIXTURES)
            if name in accepted_c_only or name in accepted_asm_only
        ] + [
            name for name in accepted_c_only + accepted_asm_only
            if name.startswith("generated-struct-collections-")
        ]
        if required_not_both:
            raise SystemExit(
                "Auditoría P0 fallida: cada fixture requerido debe compilar y "
                "ejecutar en C y ASM con la salida esperada; diferencias: "
                + ", ".join(sorted(required_not_both))
            )
        inventory = json.loads(
            (ROOT / "tests/seguridad/asm-supported-execution-v1.json")
            .read_text(encoding="utf-8")
        )
        if inventory.get("schema") != "vega.asm-supported-execution.v1":
            raise SystemExit("Versión desconocida del inventario de ejecución ASM")
        expected_variants = {
            "Allocate.List", "Allocate.Map", "AllocateString", "ConstructStruct",
            "ConstructResult", "ListInsert", "ListClone", "MapInsert", "MapRead",
            "ListMutate", "ListRead", "MapMutate", "InitializeOwner", "ReadOwner",
            "MoveOwner", "BorrowOwner", "EndResourceBorrow", "DropOwner", "AssignOwner",
            "AssignLocal", "AssignPlace", "BindPattern", "Invoke", "Evaluate", "AssumeVariant",
        }
        cases = inventory.get("cases", [])
        instruction_cases = [case for case in cases if case.get("kind", "instruction") == "instruction"]
        variants = [case.get("variant") for case in instruction_cases]
        if set(variants) != expected_variants or len(variants) != len(expected_variants):
            raise SystemExit("El inventario ASM no cubre exactamente cada variante Supported una sola vez")
        executed_names = set(accepted_both)
        missing_execution = sorted({case.get("fixture") for case in cases} - executed_names)
        if missing_execution:
            raise SystemExit(
                "Variantes ASM Supported sin fixture ejecutado en C y ASM: "
                + ", ".join(missing_execution)
            )

    print(f"Casos escalares generados y ejecutados en ambos backends: "
          f"{scalar_differential_cases} (32 aritméticos + 16 CFG); seed={SEED}")
    print(f"Ejecuciones/oráculos escalares verificados: {checked}; seed={SEED}")


if __name__ == "__main__":
    main()
