import unittest

from ownership_path_oracle import OracleViolation, State, matrix, verify


class OwnershipPathOracleTests(unittest.TestCase):
    def test_matrix_explores_branch_and_loop_paths(self):
        paths = matrix()
        self.assertGreaterEqual(paths["branch_move_safe"], 2)
        self.assertGreaterEqual(paths["loop_repeated_read"], 4)
        self.assertGreaterEqual(paths["early_return_cleanup"], 2)

    def test_move_transfers_identity_and_drop_exactly_once(self):
        state = State()
        state.apply(("init", "source"))
        state.apply(("move", "source", "destination"))
        self.assertEqual(state.owners["source"], "moved")
        state.apply(("drop", "destination"))
        state.finish()
        self.assertEqual(state.drops, {"source": 0, "destination": 1})

    def test_mutable_loan_excludes_second_loan(self):
        state = State()
        state.apply(("init", "x"))
        state.apply(("borrow", "first", "x", "mut"))
        with self.assertRaises(OracleViolation):
            state.apply(("borrow", "second", "x", "mut"))

    def test_return_ends_loans_then_drops_live_owners(self):
        paths = verify([("init", "x"), ("borrow", "r", "x", "read"),
                        ("return",)], True, "return")
        self.assertEqual(paths, 1)

    def test_invalid_path_is_not_hidden_by_valid_branch(self):
        with self.assertRaises(AssertionError):
            verify([("init", "x"),
                    ("branch", [[("read", "x")], [("move", "x", "y")]]),
                    ("read", "x")], True, "mixed")


if __name__ == "__main__":
    unittest.main()
