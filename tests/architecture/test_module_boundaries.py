import json
import subprocess
import tempfile
import unittest
from pathlib import Path

from test_module_boundaries_regressions import (
    BoundaryCycleRegressionTests,
    CfgConditionRegressionTests,
    LayerDependencyRegressionTests,
)


ROOT = Path(__file__).resolve().parents[2]
MANIFEST = ROOT / "tests" / "architecture" / "boundaries.json"
BIN = ROOT / "target" / "debug" / "architecture_boundaries"


def run(root: Path, manifest: Path = MANIFEST) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [str(BIN), "--root", str(root), "--manifest", str(manifest)],
        cwd=ROOT,
        text=True,
        capture_output=True,
        check=False,
    )


class ModuleBoundaryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        build = subprocess.run(
            ["cargo", "build", "--quiet", "--bin", "architecture_boundaries"],
            cwd=ROOT,
            text=True,
            capture_output=True,
            check=False,
        )
        if build.returncode:
            raise AssertionError(build.stderr)

    def fixture(
        self,
        main: str,
        files: dict[str, str],
        layers: dict[str, str],
        *,
        layer_rules: list[dict[str, str]] | None = None,
        edge_rules: list[dict[str, str]] | None = None,
    ) -> tuple[tempfile.TemporaryDirectory, Path, Path]:
        temporary = tempfile.TemporaryDirectory()
        root = Path(temporary.name) / "src"
        root.mkdir()
        (root / "main.rs").write_text(main, encoding="utf-8")
        for name, content in files.items():
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8")
        manifest = Path(temporary.name) / "boundaries.json"
        manifest.write_text(
            json.dumps(
                {
                    "root_layers": layers,
                    "forbidden_dependencies": layer_rules or [],
                    "forbidden_edges": edge_rules or [],
                }
            ),
            encoding="utf-8",
        )
        return temporary, root, manifest

    def test_real_module_graph_is_accepted(self) -> None:
        result = run(ROOT / "src")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("production imports", result.stdout)
        self.assertIn("test imports", result.stdout)

    def test_allowed_dependency_between_classified_layers(self) -> None:
        temp, root, manifest = self.fixture(
            "mod backend;\nmod core;\n",
            {
                "backend.rs": "use crate::core::Value;\n",
                "core.rs": "pub struct Value;\n",
            },
            {"backend": "backend", "core": "core"},
        )
        with temp:
            result = run(root, manifest)
            self.assertEqual(result.returncode, 0, result.stderr)

    def test_forbidden_dependency_reports_modules_and_rule(self) -> None:
        temp, root, manifest = self.fixture(
            "mod backend;\nmod syntax;\n",
            {
                "backend.rs": "use crate::syntax::Node;\n",
                "syntax.rs": "pub struct Node;\n",
            },
            {"backend": "backend", "syntax": "frontend"},
            layer_rules=[
                {
                    "from": "backend",
                    "to": "frontend",
                    "rule": "backend_must_not_import_frontend",
                }
            ],
        )
        with temp:
            result = run(root, manifest)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("backend -> syntax", result.stderr)
            self.assertIn("backend_must_not_import_frontend", result.stderr)

    def test_direct_cycle_is_rejected_without_explicit_edge_rules(self) -> None:
        temp, root, manifest = self.fixture(
            "mod alpha;\nmod beta;\n",
            {
                "alpha.rs": "use crate::beta::Beta;\npub struct Alpha;\n",
                "beta.rs": "use crate::alpha::Alpha;\npub struct Beta;\n",
            },
            {"alpha": "ownership", "beta": "verified-ir"},
        )
        with temp:
            result = run(root, manifest)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("alpha -> beta -> alpha", result.stderr)
            self.assertIn("crate::beta::Beta", result.stderr)
            self.assertIn("crate::alpha::Alpha", result.stderr)

    def test_indirect_cycle_reports_full_route(self) -> None:
        temp, root, manifest = self.fixture(
            "mod alpha;\nmod beta;\nmod gamma;\n",
            {
                "alpha.rs": "use crate::beta::Beta;\n",
                "beta.rs": "use crate::gamma::Gamma;\n",
                "gamma.rs": "use crate::alpha::Alpha;\n",
            },
            {
                "alpha": "ownership",
                "beta": "verified-ir",
                "gamma": "resource-ir",
            },
        )
        with temp:
            result = run(root, manifest)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("alpha -> beta -> gamma -> alpha", result.stderr)
            self.assertIn("crate::gamma::Gamma", result.stderr)

    def test_inline_path_super_grouped_import_and_reexport(self) -> None:
        temp, root, manifest = self.fixture(
            "mod package;\nmod shared;\n",
            {
                "package.rs": (
                    "use path_module::Item as LocalItem;\n"
                    "pub mod inline {\n"
                    "    use super::path_module::{Item as Imported, Other};\n"
                    "    pub use crate::shared::{Thing, nested::Deep as Reexport};\n"
                    "}\n"
                    "#[path = \"custom.rs\"] pub mod path_module;\n"
                ),
                "package/custom.rs": "pub struct Item;\npub struct Other;\n",
                "shared.rs": "pub struct Thing;\npub mod nested { pub struct Deep; }\n",
            },
            {"package": "core", "shared": "core"},
        )
        with temp:
            result = run(root, manifest)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("6 modules", result.stdout)
            self.assertIn("production imports", result.stdout)
            manifest.write_text(
                json.dumps(
                    {
                        "root_layers": {"package": "core", "shared": "core"},
                        "forbidden_dependencies": [],
                        "forbidden_edges": [
                            {
                                "from": "package::inline",
                                "to": "package::path_module",
                                "rule": "super_path_resolves_full_module_path",
                            },
                            {
                                "from": "package::inline",
                                "to": "shared::nested",
                                "rule": "grouped_reexport_resolves_full_module_path",
                            },
                        ],
                    }
                ),
                encoding="utf-8",
            )
            rejected = run(root, manifest)
            self.assertNotEqual(rejected.returncode, 0)
            self.assertIn(
                "package::inline -> package::path_module", rejected.stderr
            )
            self.assertIn("super_path_resolves_full_module_path", rejected.stderr)
            self.assertIn(
                "package::inline -> shared::nested", rejected.stderr
            )
            self.assertIn("grouped_reexport_resolves_full_module_path", rejected.stderr)

    def test_unclassified_root_module_is_rejected(self) -> None:
        temp, root, manifest = self.fixture(
            "mod classified;\nmod new_module;\n",
            {
                "classified.rs": "pub struct Known;\n",
                "new_module.rs": "pub struct New;\n",
            },
            {"classified": "core"},
        )
        with temp:
            result = run(root, manifest)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("unclassified root module: new_module", result.stderr)
            self.assertIn("module_requires_architecture_classification", result.stderr)

    def test_test_only_dependency_is_not_counted_as_production(self) -> None:
        temp, root, manifest = self.fixture(
            "mod backend;\nmod syntax;\n",
            {
                "backend.rs": (
                    "#[cfg(test)] mod tests { use crate::syntax::Node; }\n"
                    "pub struct Backend;\n"
                ),
                "syntax.rs": "pub struct Node;\n",
            },
            {"backend": "backend", "syntax": "frontend"},
            layer_rules=[
                {
                    "from": "backend",
                    "to": "frontend",
                    "rule": "production_backend_must_not_import_frontend",
                }
            ],
        )
        with temp:
            result = run(root, manifest)
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertIn("0 production imports, 1 test imports", result.stdout)

    def test_test_only_cycle_is_reported_separately(self) -> None:
        temp, root, manifest = self.fixture(
            "#[cfg(test)] mod alpha;\n#[cfg(test)] mod beta;\n",
            {
                "alpha.rs": "use crate::beta::Beta;\n",
                "beta.rs": "use crate::alpha::Alpha;\n",
            },
            {"alpha": "test-model", "beta": "test-backend"},
        )
        with temp:
            result = run(root, manifest)
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("test dependency cycle: alpha -> beta -> alpha", result.stderr)


if __name__ == "__main__":
    unittest.main()
