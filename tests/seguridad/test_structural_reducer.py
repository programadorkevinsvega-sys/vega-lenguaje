#!/usr/bin/env python3
"""Pruebas unitarias del reducer estructural, sin invocar el compilador."""
from __future__ import annotations

import unittest

from structural_reducer import reduce_structurally


class StructuralReducerTests(unittest.TestCase):
    def test_removes_irrelevant_top_level_declaration(self) -> None:
        source = (
            "struct Keep:\n    value: Int\n\n"
            "struct Dead:\n    unused: Int\n\n"
            "fn trigger():\n    print(\"failure-marker\")\n"
        )
        reduced = reduce_structurally(
            source, lambda text: "fn trigger" in text and "failure-marker" in text
        )
        self.assertIn("fn trigger", reduced)
        self.assertIn("failure-marker", reduced)
        self.assertNotIn("struct Dead", reduced)

    def test_never_returns_a_case_that_loses_the_predicate(self) -> None:
        source = "fn trigger():\n    print(\"failure-marker\")\n"
        predicate = lambda text: "failure-marker" in text
        reduced = reduce_structurally(source, predicate)
        self.assertTrue(predicate(reduced))

    def test_reduces_comma_separated_arguments(self) -> None:
        source = "fn trigger():\\n    call(1, 2, 3)\\n"
        reduced = reduce_structurally(
            source, lambda text: "fn trigger" in text and "call(" in text and "3" in text
        )
        self.assertIn("3", reduced)
        self.assertNotIn("1, 2", reduced)

    def test_rejects_non_reproducing_input(self) -> None:
        with self.assertRaises(ValueError):
            reduce_structurally("fn safe():\n    return\n", lambda _text: False)


if __name__ == "__main__":
    unittest.main()
