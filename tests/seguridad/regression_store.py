#!/usr/bin/env python3
"""Persistencia reproducible de fallos minimizados del fuzzing."""
from __future__ import annotations
import hashlib
import json
import re
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]
REGRESSIONS = ROOT / "tests" / "seguridad" / "regresiones"
def save_regression(label: str, source: str, mode: str,
                    expected_accept: bool, expected_tokens: int | None = None) -> Path:
    digest = hashlib.sha256(source.encode("utf-8")).hexdigest()[:12]
    safe_label = re.sub(r"[^A-Za-z0-9_.-]+", "-", label).strip("-") or "fuzz"
    REGRESSIONS.mkdir(parents=True, exist_ok=True)
    stem = f"{safe_label}-{digest}"
    source_path = REGRESSIONS / f"{stem}.lang"
    metadata_path = REGRESSIONS / f"{stem}.json"
    source_path.write_text(source, encoding="utf-8")
    metadata = {"source": source_path.name, "mode": mode or "frontend",
                "expected_accept": expected_accept, "sha256": digest}
    if expected_tokens is not None:
        metadata["expected_tokens"] = expected_tokens
    metadata_path.write_text(json.dumps(metadata, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return source_path
