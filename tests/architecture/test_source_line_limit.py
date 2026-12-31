#!/usr/bin/env python3
"""Enforce Vega's 300-logical-code-line source-file limit."""

from __future__ import annotations

import io
import re
import subprocess
import tokenize
import unittest
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[2]
LIMIT = 300

LANGUAGE_BY_SUFFIX = {
    ".rs": "rust",
    ".c": "c",
    ".h": "c",
    ".cc": "c",
    ".cpp": "c",
    ".cxx": "c",
    ".hh": "c",
    ".hpp": "c",
    ".hxx": "c",
    ".s": "asm",
    ".asm": "asm",
    ".py": "python",
    ".pyi": "python",
    ".sh": "shell",
    ".bash": "shell",
    ".zsh": "shell",
    ".js": "c",
    ".jsx": "c",
    ".mjs": "c",
    ".cjs": "c",
    ".ts": "c",
    ".tsx": "c",
    ".mts": "c",
    ".cts": "c",
    ".lang": "hash",
    ".vgc": "hash",
    ".yml": "hash",
    ".yaml": "hash",
    ".expected": "plain",
    ".txt": "plain",
    ".lean": "c",
    ".go": "c",
    ".java": "c",
    ".sql": "c",
    ".proto": "c",
    ".wgsl": "c",
    ".glsl": "c",
    ".vert": "c",
    ".frag": "c",
}
TEMPLATE_SUFFIXES = (".tmpl", ".template", ".j2", ".jinja", ".jinja2", ".mustache")
COMPOUND_SUFFIXES = {
    ".rs.in": "rust",
    ".c.in": "c",
    ".h.in": "c",
    ".cpp.in": "c",
    ".py.in": "python",
    ".sh.in": "shell",
    ".lang.in": "hash",
    ".vgc.in": "hash",
}

# These are file types, not directory exclusions. They are metadata or
# documentation, not executable source; committed generated source still uses
# and is counted by its language suffix.
NON_SOURCE_SUFFIX_REASONS = {
    ".md": "documentation",
    ".json": "schemas or serialized data",
    ".toml": "package/configuration metadata",
    ".lock": "dependency lock data",
    ".wormai-clean": "model prompt profile",
    ".wormai-nothink": "model prompt profile",
    ".wormai-test": "model prompt profile",
}
NON_SOURCE_NAMES = {".gitignore": "repository ignore metadata"}

# Only disposable build/dependency/cache outputs are skipped. Source under
# src/, tests/, examples/, or any other project directory is never excluded.
TEMPORARY_COMPONENT_REASONS = {
    "target": "Cargo/build output",
    "node_modules": "installed JavaScript dependencies",
    "__pycache__": "Python bytecode cache",
    ".pytest_cache": "pytest cache",
    ".mypy_cache": "mypy cache",
    ".ruff_cache": "Ruff cache",
    ".cache": "tool cache",
    ".venv": "Python virtual environment",
    "venv": "Python virtual environment",
}
EXACT_SOURCE_NAMES = {"tests/seguridad/ffi/expected"}
RUST_SKIP_TOKEN_TYPES = {
    tokenize.ENCODING,
    tokenize.ENDMARKER,
    tokenize.INDENT,
    tokenize.DEDENT,
    tokenize.NEWLINE,
    tokenize.NL,
    tokenize.COMMENT,
}


def source_kind(path: PurePosixPath) -> str | None:
    if path.as_posix() in EXACT_SOURCE_NAMES:
        return "plain"
    name = path.name.lower()
    for suffix, kind in COMPOUND_SUFFIXES.items():
        if name.endswith(suffix):
            return kind
    for suffix in TEMPLATE_SUFFIXES:
        if name.endswith(suffix):
            stem = name[: -len(suffix)]
            for code_suffix, kind in LANGUAGE_BY_SUFFIX.items():
                if stem.endswith(code_suffix):
                    return kind
            return "plain"
    return LANGUAGE_BY_SUFFIX.get(path.suffix.lower())


def python_code_lines(text: str) -> int:
    lines: set[int] = set()
    physical_lines = text.splitlines()
    try:
        tokens = tokenize.generate_tokens(io.StringIO(text).readline)
        for token in tokens:
            if token.type in RUST_SKIP_TOKEN_TYPES or not token.string.strip():
                continue
            lines.update(
                line_number
                for line_number in range(token.start[0], token.end[0] + 1)
                if physical_lines[line_number - 1].strip()
            )
    except (IndentationError, tokenize.TokenError):
        return generic_code_lines(text, "hash")
    return len(lines)


def generic_code_lines(text: str, kind: str) -> int:
    code_lines = 0
    block_depth = 0
    quote_end: str | None = None
    raw_end: str | None = None
    for line in text.splitlines():
        has_code = False
        index = 0
        while index < len(line):
            if raw_end is not None:
                close = line.find(raw_end, index)
                has_code |= bool(line[index:close if close >= 0 else len(line)].strip())
                if close < 0:
                    break
                has_code = True
                index = close + len(raw_end)
                raw_end = None
                continue
            if block_depth:
                close = line.find("*/", index)
                opening = line.find("/*", index)
                if kind == "rust" and opening >= 0 and (close < 0 or opening < close):
                    block_depth += 1
                    index = opening + 2
                elif close >= 0:
                    block_depth -= 1
                    index = close + 2
                else:
                    break
                continue
            if quote_end is not None:
                has_code |= bool(line[index:].strip())
                while index < len(line):
                    if line[index] == "\\":
                        index += 2
                    elif line.startswith(quote_end, index):
                        index += len(quote_end)
                        quote_end = None
                        break
                    else:
                        index += 1
                if quote_end is not None:
                    break
                continue
            if kind == "rust":
                raw = re.match(r"(?:br|cr|r)(#+)?\"", line[index:])
                if raw and (index == 0 or not (line[index - 1].isalnum() or line[index - 1] == "_")):
                    hashes = raw.group(1) or ""
                    raw_end = '"' + hashes
                    has_code = True
                    index += len(raw.group(0))
                    continue
            if line.startswith("/*", index) and kind in {"rust", "c"}:
                block_depth = 1
                index += 2
                continue
            if line.startswith("//", index) and kind in {"rust", "c"}:
                break
            char = line[index]
            if char in {"'", '"', "`"}:
                quote_end = char * 3 if line.startswith(char * 3, index) else char
                has_code = True
                index += len(quote_end)
                continue
            if char == "#" and kind in {"hash", "shell", "asm"}:
                if kind == "hash" or index == 0 or line[index - 1].isspace():
                    break
            if char == ";" and kind == "asm":
                break
            if not char.isspace():
                has_code = True
            index += 1
        if has_code:
            code_lines += 1
        if quote_end is not None and kind != "shell" and len(quote_end) == 1:
            quote_end = None
    return code_lines


def logical_code_lines(text: str, kind: str) -> int:
    if kind == "python":
        return python_code_lines(text)
    if kind == "plain":
        return sum(bool(line.strip()) for line in text.splitlines())
    return generic_code_lines(text, kind)


def tracked_and_untracked_files() -> list[str]:
    result = subprocess.run(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        cwd=ROOT,
        check=True,
        capture_output=True,
    )
    return sorted(item.decode("utf-8") for item in result.stdout.split(b"\0") if item)


class LogicalLineCounterTests(unittest.TestCase):
    def test_hash_and_inline_comments_are_not_code_lines(self) -> None:
        text = "# comment\nlet x = 1 # trailing comment\n\n"
        self.assertEqual(logical_code_lines(text, "hash"), 1)

    def test_c_block_comments_and_code_after_comment_are_counted(self) -> None:
        text = "/* first\ncomment */ int value; // tail\n// alone\n"
        self.assertEqual(logical_code_lines(text, "c"), 1)

    def test_rust_raw_string_template_lines_remain_code(self) -> None:
        text = 'let template = r##"\n// generated assembly\nret\n"##;\n'
        self.assertEqual(logical_code_lines(text, "rust"), 4)

    def test_python_tokenizer_ignores_comments_but_counts_docstrings(self) -> None:
        text = '# comment\n"""line one\nline two"""\nvalue = 1  # tail\n'
        self.assertEqual(logical_code_lines(text, "python"), 3)


class RepositorySourceLimitTests(unittest.TestCase):
    def test_every_first_party_source_file_has_at_most_300_logical_lines(self) -> None:
        source_files: list[tuple[str, str, int, int]] = []
        unclassified: list[str] = []
        binaries: list[str] = []
        for name in tracked_and_untracked_files():
            path = PurePosixPath(name)
            if any(part in TEMPORARY_COMPONENT_REASONS for part in path.parts):
                continue
            source_path = ROOT / name
            if not source_path.is_file():
                continue
            data = source_path.read_bytes()
            if b"\0" in data:
                binaries.append(name)
                continue
            kind = source_kind(path)
            if kind is None:
                suffix = path.suffix.lower()
                if name in NON_SOURCE_NAMES or suffix in NON_SOURCE_SUFFIX_REASONS:
                    continue
                if path.name == ".gitignore":
                    continue
                unclassified.append(name)
                continue
            text = data.decode("utf-8")
            physical = len(text.splitlines())
            logical = logical_code_lines(text, kind)
            source_files.append((name, kind, logical, physical))

        self.assertFalse(
            unclassified,
            "Classify each new file type as source or non-source with a reason:\n"
            + "\n".join(unclassified),
        )
        self.assertTrue(source_files, "No first-party source files were checked")
        max_logical = max(source_files, key=lambda item: item[2])
        max_physical = max(source_files, key=lambda item: item[3])
        violations = [item for item in source_files if item[2] > LIMIT]
        print(
            f"Checked {len(source_files)} source/fixture files; "
            f"max logical: {max_logical[0]}={max_logical[2]}; "
            f"max physical: {max_physical[0]}={max_physical[3]}; "
            f"binary source-suffix files skipped: {len(binaries)}."
        )
        details = "\n".join(
            f"{name}: {logical} logical code lines, {physical} physical lines"
            for name, _, logical, physical in sorted(
                violations, key=lambda item: (-item[2], item[0])
            )
        )
        self.assertFalse(
            violations,
            f"Maximum is {LIMIT} logical lines inclusive; split these files:\n{details}",
        )


if __name__ == "__main__":
    unittest.main()
