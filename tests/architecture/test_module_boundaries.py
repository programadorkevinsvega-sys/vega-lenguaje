import subprocess
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
MANIFEST = ROOT / "tests" / "architecture" / "boundaries.json"
NEGATIVE_MANIFEST = ROOT / "tests" / "architecture" / "negative_boundaries.json"


def run(root: Path, manifest: Path) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [
            "cargo",
            "run",
            "--quiet",
            "--bin",
            "architecture_boundaries",
            "--",
            "--root",
            str(root),
            "--manifest",
            str(manifest),
        ],
        cwd=ROOT,
        text=True,
        capture_output=True,
        check=False,
    )


def test_real_module_graph_is_accepted() -> None:
    result = run(ROOT / "src", MANIFEST)
    assert result.returncode == 0, result.stderr
    assert "modules, graph verified" in result.stdout


def test_negative_dependency_has_source_destination_and_rule() -> None:
    with tempfile.TemporaryDirectory() as directory:
        fixture = Path(directory)
        src = fixture / "src"
        src.mkdir()
        (src / "main.rs").write_text(
            "mod backends;\nmod ast;\n",
            encoding="utf-8",
        )
        (src / "backends.rs").write_text(
            "use crate::ast::Node;\n",
            encoding="utf-8",
        )
        (src / "ast.rs").write_text("pub struct Node;\n", encoding="utf-8")
        result = run(src, NEGATIVE_MANIFEST)
        assert result.returncode != 0
        diagnostic = result.stderr
        assert "backends" in diagnostic
        assert "ast" in diagnostic
        assert "backends_import_ast_or_parser" in diagnostic


def test_inline_and_path_modules_are_resolved() -> None:
    with tempfile.TemporaryDirectory() as directory:
        fixture = Path(directory)
        src = fixture / "src"
        src.mkdir()
        (src / "main.rs").write_text(
            "#[path = \"nested/child.rs\"]\nmod child;\n"
            "mod inline { use crate::child::Item; }\n",
            encoding="utf-8",
        )
        (src / "nested").mkdir()
        (src / "nested" / "child.rs").write_text(
            "pub struct Item;\n",
            encoding="utf-8",
        )
        result = run(src, MANIFEST)
        assert result.returncode == 0, result.stderr


class ModuleBoundaryTests(unittest.TestCase):
    def test_real_module_graph_is_accepted(self) -> None:
        test_real_module_graph_is_accepted()

    def test_negative_dependency_has_source_destination_and_rule(self) -> None:
        test_negative_dependency_has_source_destination_and_rule()

    def test_inline_and_path_modules_are_resolved(self) -> None:
        test_inline_and_path_modules_are_resolved()


if __name__ == "__main__":
    unittest.main()
