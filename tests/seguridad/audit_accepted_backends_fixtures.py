from __future__ import annotations

import json
import subprocess
from pathlib import Path

from audit_accepted_backends_context import (
    COMPILER,
    P0_REQUIRED_FIXTURES,
    ROOT,
    SEED,
    is_p0_required_fixture,
    preserve_failure,
    reduce_integer_literals,
    run,
    run_sanitized,
)
from oracle_resources import Oracle


def audit_accepted_fixtures(work: Path) -> None:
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
        "ConstructResult", "ListInsert", "ListClone", "MapClone", "MapInsert", "MapRead",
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

