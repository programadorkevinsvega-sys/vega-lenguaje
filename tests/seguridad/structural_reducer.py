#!/usr/bin/env python3
"""Reductor estructural determinista para casos de fuzzing Vega.

No decide si un programa es correcto: recibe un predicado que reproduce
el mismo fallo y conserva únicamente transformaciones que lo mantienen.
"""
from __future__ import annotations

import re
from collections.abc import Callable

Predicate = Callable[[str], bool]


def _indent(line: str) -> int:
    return len(line) - len(line.lstrip(" "))


def _top_level_units(source: str) -> list[tuple[int, int]]:
    lines = source.splitlines(keepends=True)
    starts = [i for i, line in enumerate(lines) if line.strip() and _indent(line) == 0]
    if not starts:
        return [(0, len(lines))] if lines else []
    units = []
    if starts[0] > 0:
        units.append((0, starts[0]))
    for index, start in enumerate(starts):
        end = starts[index + 1] if index + 1 < len(starts) else len(lines)
        units.append((start, end))
    return units


def _statement_units(source: str) -> list[tuple[int, int]]:
    lines = source.splitlines(keepends=True)
    units: list[tuple[int, int]] = []
    for index, line in enumerate(lines):
        if not line.strip():
            continue
        indent = _indent(line)
        if indent == 0:
            continue
        end = index + 1
        while end < len(lines):
            candidate = lines[end]
            if candidate.strip() and _indent(candidate) <= indent:
                break
            end += 1
        units.append((index, end))
    return units


def _try_chunks(lines: list[str], ranges: list[tuple[int, int]],
                predicate: Predicate) -> tuple[list[str], bool]:
    granularity = 2
    changed = False
    while len(ranges) >= 1:
        chunk = max(1, (len(ranges) + granularity - 1) // granularity)
        accepted = False
        for offset in range(0, len(ranges), chunk):
            selected = ranges[offset:offset + chunk]
            removed = {i for start, end in selected for i in range(start, end)}
            candidate = [line for i, line in enumerate(lines) if i not in removed]
            text = "".join(candidate)
            if text.strip() and predicate(text):
                lines = candidate
                ranges = _top_level_units("".join(lines))
                accepted = changed = True
                granularity = max(2, granularity - 1)
                break
        if accepted:
            continue
        if granularity >= len(ranges):
            break
        granularity = min(len(ranges), granularity * 2)
    return lines, changed



def _comma_list_candidates(source: str) -> list[str]:
    """Genera candidatos quitando elementos de listas delimitadas y balanceadas."""
    pairs = {")": "(", "]": "[", "}": "{"}
    stack: list[dict[str, object]] = []
    candidates: list[str] = []
    quote = ""
    escaped = False
    comment = False
    for index, char in enumerate(source):
        if comment:
            if char == "\n":
                comment = False
            continue
        if quote:
            if escaped:
                escaped = False
            elif char == "\\":
                escaped = True
            elif char == quote:
                quote = ""
            continue
        if char == "#":
            comment = True
        elif char in ("'", '"'):
            quote = char
        elif char in "([{":
            stack.append({"open": char, "start": index, "commas": []})
        elif char == "," and stack:
            stack[-1]["commas"].append(index)
        elif char in pairs and stack and stack[-1]["open"] == pairs[char]:
            frame = stack.pop()
            commas = frame["commas"]
            if not commas:
                continue
            start = int(frame["start"]) + 1
            bounds = [start] + [int(pos) + 1 for pos in commas]
            ends = [int(pos) for pos in commas] + [index]
            for item, (left, right) in enumerate(zip(bounds, ends)):
                if not source[left:right].strip():
                    continue
                if item < len(commas):
                    remove_start, remove_end = left, int(commas[item]) + 1
                else:
                    remove_start, remove_end = int(commas[item - 1]), right
                candidates.append(source[:remove_start] + source[remove_end:])
    return candidates


def reduce_structurally(source: str, predicate: Predicate,
                        max_passes: int = 8) -> str:
    """Aplica reducción por declaraciones, sentencias y expresiones."""
    if not predicate(source):
        raise ValueError("el caso inicial no reproduce el fallo")
    current = source
    for _ in range(max_passes):
        before = current
        lines = current.splitlines(keepends=True)
        units = _top_level_units(current)
        lines, _ = _try_chunks(lines, units, predicate)
        current = "".join(lines)

        # Reducción por bloques/sentencias, recalculando rangos tras cada éxito.
        for _ in range(3):
            lines = current.splitlines(keepends=True)
            ranges = _statement_units(current)
            if not ranges:
                break
            reduced = False
            for start, end in ranges:
                candidate = "".join(lines[:start] + lines[end:])
                if candidate.strip() and predicate(candidate):
                    current = candidate
                    reduced = True
                    break
            if not reduced:
                break

        # Simplificaciones locales conservadoras: el predicado valida sintaxis
        # y conserva la clase exacta de divergencia/crash del llamador.
        substitutions = [
            (r"\b(?:-?\d{2,})\b", "0"),
            (r'"[^"\n]{2,}"', '""'),
        ]
        for pattern, replacement in substitutions:
            matches = list(re.finditer(pattern, current))
            for match in reversed(matches):
                candidate = current[:match.start()] + replacement + current[match.end():]
                if candidate != current and predicate(candidate):
                    current = candidate
        # Reduce también campos, parámetros y argumentos separados por comas.
        for _ in range(2):
            reduced_list = False
            for candidate in _comma_list_candidates(current)[:80]:
                if candidate.strip() and predicate(candidate):
                    current = candidate
                    reduced_list = True
                    break
            if not reduced_list:
                break
        if current == before:
            break
    return current
