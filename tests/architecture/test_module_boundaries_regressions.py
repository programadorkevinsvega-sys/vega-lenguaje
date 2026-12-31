import json
import subprocess
import tempfile
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
BIN = ROOT / "target" / "debug" / "architecture_boundaries"


class BoundaryRegressionCase(unittest.TestCase):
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

    def run_fixture(
        self,
        main: str,
        files: dict[str, str],
        layers: dict[str, str],
        forbidden_dependencies: list[dict[str, str]] | None = None,
    ) -> subprocess.CompletedProcess[str]:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory) / "src"
            root.mkdir()
            (root / "main.rs").write_text(main, encoding="utf-8")
            for name, content in files.items():
                path = root / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(content, encoding="utf-8")
            manifest = Path(directory) / "boundaries.json"
            manifest.write_text(
                json.dumps(
                    {
                        "root_layers": layers,
                        "forbidden_dependencies": forbidden_dependencies
                        or [
                            {
                                "from": "backend",
                                "to": "frontend",
                                "rule": "backend_must_not_import_frontend",
                            }
                        ],
                        "forbidden_edges": [],
                    }
                ),
                encoding="utf-8",
            )
            return subprocess.run(
                [str(BIN), "--root", str(root), "--manifest", str(manifest)],
                cwd=ROOT,
                text=True,
                capture_output=True,
                check=False,
            )


class BoundaryCycleRegressionTests(BoundaryRegressionCase):
    def test_cycle_within_one_layer_is_not_an_architecture_cycle(self) -> None:
        result = self.run_fixture(
            "mod alpha;\nmod beta;\n",
            {
                "alpha.rs": "use crate::beta::Beta;\npub struct Alpha;\n",
                "beta.rs": "use crate::alpha::Alpha;\npub struct Beta;\n",
            },
            {"alpha": "A", "beta": "A"},
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertNotIn("dependency cycle", result.stdout + result.stderr)

    def test_same_layer_segment_in_cross_layer_cycle_is_reported(self) -> None:
        result = self.run_fixture(
            "mod alpha;\nmod beta;\nmod gamma;\n",
            {
                "alpha.rs": "use crate::beta::Beta;\n",
                "beta.rs": "use crate::gamma::Gamma;\n",
                "gamma.rs": "use crate::alpha::Alpha;\n",
            },
            {"alpha": "A", "beta": "A", "gamma": "B"},
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("alpha -> beta -> gamma -> alpha", result.stderr)
        for import_path in (
            "crate::beta::Beta",
            "crate::gamma::Gamma",
            "crate::alpha::Alpha",
        ):
            self.assertIn(import_path, result.stderr)

    def test_indirect_cross_layer_cycle_reports_full_route_and_imports(self) -> None:
        result = self.run_fixture(
            "mod alpha;\nmod beta;\nmod gamma;\nmod delta;\n",
            {
                "alpha.rs": "use crate::beta::Beta;\n",
                "beta.rs": "use crate::gamma::Gamma;\n",
                "gamma.rs": "use crate::delta::Delta;\n",
                "delta.rs": "use crate::alpha::Alpha;\n",
            },
            {"alpha": "A", "beta": "A", "gamma": "B", "delta": "C"},
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("alpha -> beta -> gamma -> delta -> alpha", result.stderr)
        for import_path in (
            "crate::beta::Beta",
            "crate::gamma::Gamma",
            "crate::delta::Delta",
            "crate::alpha::Alpha",
        ):
            self.assertIn(import_path, result.stderr)

    def test_test_only_cycle_stays_in_test_scope_with_internal_edge(self) -> None:
        result = self.run_fixture(
            "#[cfg(test)] mod alpha;\n#[cfg(test)] mod beta;\n#[cfg(test)] mod gamma;\n",
            {
                "alpha.rs": "use crate::beta::Beta;\n",
                "beta.rs": "use crate::gamma::Gamma;\n",
                "gamma.rs": "use crate::alpha::Alpha;\n",
            },
            {"alpha": "A", "beta": "A", "gamma": "B"},
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("test dependency cycle: alpha -> beta -> gamma -> alpha", result.stderr)
        self.assertNotIn("production dependency cycle", result.stderr)
        for import_path in (
            "crate::beta::Beta",
            "crate::gamma::Gamma",
            "crate::alpha::Alpha",
        ):
            self.assertIn(import_path, result.stderr)


class CfgConditionRegressionTests(BoundaryRegressionCase):
    def check_import(self, condition: str) -> subprocess.CompletedProcess[str]:
        return self.run_fixture(
            "mod backend;\nmod syntax;\n",
            {
                "backend.rs": (
                    f"#[cfg({condition})] use crate::syntax::Node;\n"
                    "pub struct Backend;\n"
                ),
                "syntax.rs": "pub struct Node;\n",
            },
            {"backend": "backend", "syntax": "frontend"},
        )

    def test_test_and_all_test_cfg_are_test_only(self) -> None:
        for condition in ("test", 'all(test, feature = "x")'):
            with self.subTest(condition=condition):
                result = self.check_import(condition)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn("0 production imports, 1 test imports", result.stdout)

    def test_not_test_and_mixed_cfg_cannot_evade_production_rules(self) -> None:
        conditions = (
            "not(test)",
            'any(test, feature = "x")',
            'not(any(test, feature = "x"))',
            "all(test, not(test))",
        )
        for condition in conditions:
            with self.subTest(condition=condition):
                result = self.check_import(condition)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("backend -> syntax", result.stderr)
                self.assertIn(
                    "backend_must_not_import_frontend", result.stderr
                )

    def test_unanalysed_conditional_attributes_fail_explicitly(self) -> None:
        cases = (
            ('#[cfg_attr(test, cfg(test))]', "cfg_attr"),
            ("#[cfg(custom(test))]", "operador cfg no analizado"),
        )
        for attribute, diagnostic in cases:
            with self.subTest(attribute=attribute):
                result = self.run_fixture(
                    "mod backend;\nmod syntax;\n",
                    {
                        "backend.rs": (
                            f"{attribute} use crate::syntax::Node;\n"
                            "pub struct Backend;\n"
                        ),
                        "syntax.rs": "pub struct Node;\n",
                    },
                    {"backend": "backend", "syntax": "frontend"},
                )
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(diagnostic, result.stderr)


class LayerDependencyRegressionTests(BoundaryRegressionCase):
    def test_verified_ir_cannot_depend_on_resource_ir(self) -> None:
        result = self.run_fixture(
            "mod verified_ir;\nmod resource_ir;\n",
            {
                "verified_ir.rs": "use crate::resource_ir::ResourceSsaModule;\n",
                "resource_ir.rs": "pub struct ResourceSsaModule;\n",
            },
            {"verified_ir": "verified-ir", "resource_ir": "resource-ir"},
            [
                {
                    "from": "verified-ir",
                    "to": "resource-ir",
                    "rule": "verified_ir_must_not_depend_on_resource_ir",
                }
            ],
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("verified_ir -> resource_ir", result.stderr)
        self.assertIn("verified_ir_must_not_depend_on_resource_ir", result.stderr)


if __name__ == "__main__":
    unittest.main()
