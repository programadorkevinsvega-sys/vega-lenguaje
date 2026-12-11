"""Independent path-sensitive ownership, loan and destruction oracle.

The model deliberately knows nothing about Vega diagnostics or compiler internals.
It explores every branch and every loop count from zero through the supplied bound.
"""
from __future__ import annotations

from copy import deepcopy


class OracleViolation(AssertionError):
    pass


class State:
    def __init__(self):
        self.owners: dict[str, str] = {}
        self.loans: dict[str, tuple[str, str]] = {}
        self.drops: dict[str, int] = {}
        self.returned = False

    def owner(self, name: str) -> None:
        if self.owners.get(name) != "live":
            raise OracleViolation(f"owner {name} is not live")

    def apply(self, event: tuple) -> None:
        op = event[0]
        if op == "init":
            name = event[1]
            if name in self.owners:
                raise OracleViolation(f"owner {name} initialized twice")
            self.owners[name], self.drops[name] = "live", 0
        elif op == "move":
            src, dst = event[1:]
            self.owner(src)
            if dst in self.owners or self._loans(src):
                raise OracleViolation(f"invalid move {src} -> {dst}")
            self.owners[src] = "moved"
            self.owners[dst], self.drops[dst] = "live", 0
        elif op == "borrow":
            loan, owner, mode = event[1:]
            self.owner(owner)
            if loan in self.loans or mode not in ("read", "mut"):
                raise OracleViolation(f"invalid loan {loan}")
            active = [kind for target, kind in self.loans.values()
                      if target == owner]
            if mode == "mut" and active or mode == "read" and "mut" in active:
                raise OracleViolation(f"loan alias on {owner}")
            self.loans[loan] = (owner, mode)
        elif op == "end":
            loan = event[1]
            if loan not in self.loans:
                raise OracleViolation(f"loan {loan} is not active")
            del self.loans[loan]
        elif op in ("read", "write", "drop"):
            owner = event[1]
            self.owner(owner)
            active = self._loans(owner)
            if op == "read" and "mut" in active:
                raise OracleViolation(f"read conflicts with mut loan on {owner}")
            if op in ("write", "drop") and active:
                raise OracleViolation(f"{op} conflicts with loan on {owner}")
            if op == "drop":
                self._drop(owner)
        else:
            raise OracleViolation(f"unknown event {op}")

    def _loans(self, owner: str) -> list[str]:
        return [kind for target, kind in self.loans.values() if target == owner]

    def _drop(self, owner: str) -> None:
        self.owner(owner)
        self.owners[owner] = "dropped"
        self.drops[owner] += 1
        if self.drops[owner] != 1:
            raise OracleViolation(f"owner {owner} destroyed more than once")

    def finish(self) -> None:
        # Function exit ends local loans before running owner cleanup.
        self.loans.clear()
        for name, status in list(self.owners.items()):
            if status == "live":
                self._drop(name)
        for name, status in self.owners.items():
            if status == "live" or self.drops[name] != (1 if status == "dropped" else 0):
                raise OracleViolation(f"unbalanced terminal state for {name}")


def _walk(events: list[tuple], state: State) -> list[State]:
    states = [state]
    for event in events:
        next_states: list[State] = []
        for current in states:
            op = event[0]
            if current.returned:
                next_states.append(current)
            elif op == "branch":
                for arm in event[1]:
                    next_states.extend(_walk(arm, deepcopy(current)))
            elif op == "loop":
                body, maximum = event[1], event[2]
                for count in range(maximum + 1):
                    branch = deepcopy(current)
                    for _ in range(count):
                        branch_states = _walk(body, branch)
                        if len(branch_states) != 1:
                            raise OracleViolation("nested branching loop requires explicit CFG")
                        branch = branch_states[0]
                    next_states.append(branch)
            elif op == "return":
                current.finish()
                current.returned = True
                next_states.append(current)
            else:
                current.apply(event)
                next_states.append(current)
        states = next_states
    return states


def verify(events: list[tuple], expected_safe: bool, label: str) -> int:
    """Return explored terminal paths; fail if model safety disagrees with expectation."""
    try:
        states = _walk(events, State())
        for state in states:
            if not state.returned:
                state.finish()
        safe = True
    except OracleViolation:
        safe = False
        states = []
    if safe != expected_safe:
        raise AssertionError(
            f"{label}: independent oracle expected safe={expected_safe}, got {safe}"
        )
    return len(states)


def matrix() -> dict[str, int]:
    """Exhaustive small path matrix used by the compositional Vega generator."""
    cases = {
        "branch_move_safe": ([("init", "left"), ("init", "right"),
            ("branch", [[("move", "left", "taken")], [("read", "left")]])], True),
        "branch_move_unsafe": ([("init", "x"),
            ("branch", [[("move", "x", "moved")], []]), ("read", "x")], False),
        "loop_repeated_read": ([("init", "x"),
            ("loop", [("borrow", "r", "x", "read"), ("end", "r"),
                      ("read", "x")], 3)], True),
        "loop_move_then_read": ([("init", "x"),
            ("loop", [("move", "x", "iteration_owner")], 3),
            ("read", "x")], False),
        "early_return_cleanup": ([("init", "a"), ("init", "b"),
            ("borrow", "view", "a", "read"),
            ("branch", [[("return",)], [("end", "view")]])], True),
        "loan_blocks_drop": ([("init", "x"), ("borrow", "view", "x", "read"),
                              ("drop", "x")], False),
        "loan_end_then_drop": ([("init", "x"), ("borrow", "view", "x", "read"),
                                ("end", "view"), ("drop", "x")], True),
        "double_drop": ([("init", "x"), ("drop", "x"), ("drop", "x")], False),
        "mutable_alias": ([("init", "x"), ("borrow", "a", "x", "mut"),
                           ("borrow", "b", "x", "mut")], False),
    }
    return {name: verify(events, expected, name)
            for name, (events, expected) in cases.items()}
