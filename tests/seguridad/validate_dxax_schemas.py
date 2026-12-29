#!/usr/bin/env python3
"""Invoca productores DX/AX reales y valida todos los contratos JSON publicados."""
from __future__ import annotations

import hashlib
import json
import subprocess
import tempfile
from pathlib import Path

from jsonschema import Draft202012Validator
from referencing import Registry, Resource

ROOT = Path(__file__).resolve().parents[2]
SCHEMAS = ROOT / "docs" / "schemas"
COMPILER = ROOT / "target" / "debug" / "lenguaje"


def load_schemas() -> tuple[dict[str, dict], dict[str, dict]]:
    by_name: dict[str, dict] = {}
    by_id: dict[str, dict] = {}
    for path in sorted(SCHEMAS.glob("*.json")):
        schema = json.loads(path.read_text(encoding="utf-8"))
        Draft202012Validator.check_schema(schema)
        by_name[path.name] = schema
        if "$id" in schema:
            by_id[schema["$id"]] = schema
    return by_name, by_id


def validate(schema: dict, document: dict, registry: dict[str, dict], label: str) -> None:
    refs = Registry().with_resources(
        (schema_id, Resource.from_contents(value))
        for schema_id, value in registry.items()
    )
    errors = sorted(
        Draft202012Validator(schema, registry=refs).iter_errors(document),
        key=lambda error: list(error.absolute_path),
    )
    if errors:
        formatted = "\n".join(f"{list(error.absolute_path)}: {error.message}" for error in errors)
        raise SystemExit(f"{label} no cumple su schema:\n{formatted}")


def produce(*args: str, ok: bool = True) -> dict:
    result = subprocess.run(
        [str(COMPILER), *args], cwd=ROOT, capture_output=True, text=True,
        timeout=45, check=False,
    )
    if (result.returncode == 0) != ok:
        raise SystemExit(f"Productor {' '.join(args)} terminó {result.returncode}:\n{result.stdout}\n{result.stderr}")
    try:
        value = json.loads(result.stdout)
    except json.JSONDecodeError as error:
        raise SystemExit(f"Productor {' '.join(args)} no emitió JSON puro: {error}\n{result.stdout}") from error
    if not isinstance(value, dict):
        raise SystemExit(f"Productor {' '.join(args)} no emitió un objeto JSON")
    return value


def validate_rejections(schema: dict, valid: dict, registry: dict[str, dict], label: str) -> None:
    required_field = schema["required"][0]
    invalid_type = {**valid, required_field: 17}
    invalid_value = {**valid, required_field: "unregistered-value"}
    candidates = [
        {key: value for key, value in valid.items() if key != required_field},
        invalid_type,
        invalid_value,
        {**valid, "not_in_contract": True},
    ]
    for index, candidate in enumerate(candidates):
        refs = Registry().with_resources(
            (schema_id, Resource.from_contents(value))
            for schema_id, value in registry.items()
        )
        if not list(Draft202012Validator(schema, registry=refs).iter_errors(candidate)):
            raise SystemExit(f"{label} aceptó mutación inválida #{index + 1}")


def run_mcp(workspace_file: str) -> tuple[dict, dict]:
    process = subprocess.Popen(
        [str(COMPILER), "--mcp-server"], cwd=ROOT,
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        text=True,
    )
    requests = [
        {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "vega-schema-test", "version": "1"}}},
        {"jsonrpc": "2.0", "method": "notifications/initialized"},
        {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}},
        {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "vega.check", "arguments": {"path": workspace_file}}},
        {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "vega.check", "arguments": {"path": "../outside.lang"}}},
    ]
    assert process.stdin is not None
    process.stdin.write("".join(json.dumps(request) + "\n" for request in requests))
    process.stdin.close()
    stdout = process.stdout.read() if process.stdout else ""
    stderr = process.stderr.read() if process.stderr else ""
    code = process.wait(timeout=10)
    if code:
        raise SystemExit(f"MCP server falló ({code}): {stderr}\n{stdout}")
    responses = [json.loads(line) for line in stdout.splitlines() if line.strip()]
    if len(responses) != 4:
        raise SystemExit(f"MCP respondió {len(responses)} mensajes; se esperaban 4: {stdout}")
    success = responses[2]["result"]["structuredContent"]
    failure = responses[3]["result"]["structuredContent"]
    return success, failure


def main() -> None:
    schemas, registry = load_schemas()
    codes = json.loads((SCHEMAS / "vega-diagnostic-codes-v1.json").read_text(encoding="utf-8"))
    code_entries = codes["entries"]
    codes_seen = [entry["code"] for entry in code_entries]
    if len(codes_seen) != len(set(codes_seen)):
        raise SystemExit("El registro de diagnósticos contiene códigos duplicados")

    source = "tests/seguridad/positivos/resource_ssa_string_transfer.lang"
    check = produce("--format=json", source)
    validate(schemas["vega-check-result-v1.schema.json"], check, registry, "check exitoso")

    capabilities = produce("--capabilities", "--format=json")
    validate(schemas["vega-capabilities-v1.schema.json"], capabilities, registry, "capabilities")

    context = produce("--agent-context", "--format=json", source)
    validate(schemas["vega-agent-context-v1.schema.json"], context, registry, "agent-context")

    symbols = produce("--symbols", "--format=json", source)
    validate(schemas["vega-symbol-signature-v1.schema.json"], symbols, registry, "symbols")
    if not symbols["symbols"] or not any(item["name"] == "main" for item in symbols["symbols"]):
        raise SystemExit("El productor de símbolos no reportó main del fixture real")

    proof = produce("--proof-status", "--format=json")
    validate(schemas["vega-proof-status-v1.schema.json"], proof, registry, "proof status")
    if proof["overall_status"] != "pending" or any(item["status"] == "checked" for item in proof["obligations"]):
        raise SystemExit("Proof status afirmó un resultado que no ha sido comprobado por núcleo formal")

    diagnostic_source = ROOT / "tests/seguridad/negativos/uso_despues_de_mover.lang"
    check_error = produce("--format=json", str(diagnostic_source), ok=False)
    validate(schemas["vega-check-result-v1.schema.json"], check_error, registry, "check con error real")
    if check_error["ok"] or not check_error["diagnostics"]:
        raise SystemExit("El check fallido no produjo diagnóstico")
    diagnostic_v2 = check_error["diagnostics"][0]
    validate(schemas["vega-diagnostic-v2.schema.json"], diagnostic_v2, registry, "diagnóstico v2 real")
    diagnostic_v1 = produce("--format=json", "--diagnostic-schema", "v1", str(diagnostic_source), ok=False)
    validate(schemas["vega-diagnostic-v1.schema.json"], diagnostic_v1, registry, "diagnóstico v1 real")
    if diagnostic_v1["code"] != diagnostic_v2["code"]:
        raise SystemExit("La conversión v1/v2 cambió el código estable del diagnóstico")
    if diagnostic_v1.get("primary_span") != diagnostic_v2.get("primary_span"):
        raise SystemExit("La conversión compatible v1/v2 perdió o alteró el span real")
    span = diagnostic_v2.get("primary_span")
    if not span or span["file"] != str(diagnostic_source) or span["start"]["line"] < 1:
        raise SystemExit("El diagnóstico de ownership no conservó el archivo/línea real")

    with tempfile.TemporaryDirectory(prefix="vega-dxax-schema-") as directory:
        executable = Path(directory) / "built-c"
        build = produce("--build", "--format=json", "--backend=c", "-o", str(executable), source)
        validate(schemas["vega-build-result-v1.schema.json"], build, registry, "build real")
        artifact = executable.read_bytes()
        if build["outputs"][0]["sha256"] != hashlib.sha256(artifact).hexdigest():
            raise SystemExit("El hash en build-result no coincide con el ejecutable producido")
        validate_rejections(schemas["vega-build-result-v1.schema.json"], build, registry, "build-result")

        build_error = produce(
            "--build", "--format=json", "--backend=c",
            "tests/seguridad/negativos/uso_despues_de_mover.lang", ok=False,
        )
        validate(schemas["vega-build-result-v1.schema.json"], build_error, registry, "build fallido real")
        if build_error["ok"] or not build_error["diagnostics"] or build_error["outputs"]:
            raise SystemExit("El build fallido no conservó diagnóstico ni dejó outputs vacíos")
        validate(schemas["vega-diagnostic-v2.schema.json"], build_error["diagnostics"][0], registry, "diagnóstico de build fallido")

        smoke = produce("--test", "--format=json", "--backend=asm", source)
        validate(schemas["vega-test-results-v1.schema.json"], smoke, registry, "test runner real")
        if smoke["summary"] != {"total": 1, "passed": 1, "failed": 0, "skipped": 0}:
            raise SystemExit(f"Resumen de smoke test incorrecto: {smoke['summary']}")

        nonzero_source = Path(directory) / "nonzero.lang"
        nonzero_source.write_text("fn main() -> Int:\n    return 7\n", encoding="utf-8")
        failed_smoke = produce("--test", "--format=json", "--backend=c", str(nonzero_source), ok=False)
        validate(schemas["vega-test-results-v1.schema.json"], failed_smoke, registry, "test runner fallido real")
        if failed_smoke["ok"] or failed_smoke["summary"] != {"total": 1, "passed": 0, "failed": 1, "skipped": 0}:
            raise SystemExit(f"El runner no reportó el fallo de ejecución: {failed_smoke}")

    mcp_ok, mcp_error = run_mcp(source)
    validate(schemas["vega-mcp-tool-result-v1.schema.json"], mcp_ok, registry, "MCP tools/call real exitoso")
    validate(schemas["vega-mcp-tool-result-v1.schema.json"], mcp_error, registry, "MCP tools/call real fallido")
    validate(schemas["vega-mcp-error-v1.schema.json"], mcp_error["error"], registry, "MCP error real")

    for name, document in (
        ("vega-check-result-v1.schema.json", check),
        ("vega-capabilities-v1.schema.json", capabilities),
        ("vega-agent-context-v1.schema.json", context),
        ("vega-symbol-signature-v1.schema.json", symbols),
        ("vega-proof-status-v1.schema.json", proof),
        ("vega-diagnostic-v2.schema.json", diagnostic_v2),
        ("vega-diagnostic-v1.schema.json", diagnostic_v1),
        ("vega-build-result-v1.schema.json", build_error),
        ("vega-test-results-v1.schema.json", smoke),
        ("vega-test-results-v1.schema.json", failed_smoke),
        ("vega-mcp-tool-result-v1.schema.json", mcp_ok),
        ("vega-mcp-error-v1.schema.json", mcp_error["error"]),
    ):
        validate_rejections(schemas[name], document, registry, name)

    print("DX/AX: schemas válidos; productores reales cubren check/error, diagnostic v1/v2, build success/error, tests pass/fail, symbols, capabilities, agent-context, proof-status y MCP success/error; mutaciones inválidas rechazadas.")


if __name__ == "__main__":
    main()
