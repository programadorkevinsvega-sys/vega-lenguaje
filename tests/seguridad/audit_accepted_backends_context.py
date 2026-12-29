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
