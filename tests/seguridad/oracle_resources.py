#!/usr/bin/env python3
"""Oráculo independiente para identidad, ownership, préstamos y destrucción."""
from __future__ import annotations

from dataclasses import dataclass, field


class Violation(Exception):
    pass


@dataclass
class Resource:
    shared: int = 0
    mutable: bool = False
    drops: int = 0


@dataclass
class Owner:
    identity: str
    state: str = "live"


@dataclass
class Oracle:
    owners: dict[str, Owner] = field(default_factory=dict)
    resources: dict[str, Resource] = field(default_factory=dict)

    def create(self, name: str) -> None:
        if name in self.owners or name in self.resources:
            raise Violation("identity-reused")
        self.resources[name] = Resource()
        self.owners[name] = Owner(name)

    def _owner(self, name: str) -> Owner:
        owner = self.owners.get(name)
        if owner is None or owner.state != "live":
            raise Violation("not-live")
        return owner

    def _live(self, name: str) -> Resource:
        owner = self._owner(name)
        return self.resources[owner.identity]

    def read(self, name: str) -> None:
        if self._live(name).mutable:
            raise Violation("read-during-mut-loan")

    def borrow_shared(self, name: str) -> None:
        item = self._live(name)
        if item.mutable:
            raise Violation("shared-with-mut-loan")
        item.shared += 1

    def borrow_mut(self, name: str) -> None:
        item = self._live(name)
        if item.mutable or item.shared:
            raise Violation("overlapping-loans")
        item.mutable = True

    def end_shared(self, name: str) -> None:
        item = self._live(name)
        if item.shared == 0:
            raise Violation("loan-underflow")
        item.shared -= 1

    def end_mut(self, name: str) -> None:
        item = self._live(name)
        if not item.mutable:
            raise Violation("no-mut-loan")
        item.mutable = False

    def move(self, source: str, target: str) -> None:
        owner = self._owner(source)
        item = self.resources[owner.identity]
        if item.shared or item.mutable:
            raise Violation("move-while-borrowed")
        if target in self.owners:
            raise Violation("target-already-initialized")
        owner.state = "moved"
        self.owners[target] = Owner(owner.identity)

    def drop(self, name: str) -> None:
        owner = self._owner(name)
        item = self.resources[owner.identity]
        if item.shared or item.mutable:
            raise Violation("drop-while-borrowed")
        if item.drops:
            raise Violation("double-drop")
        owner.state = "dropped"
        item.drops += 1

    def assert_exactly_once(self, name: str) -> None:
        owner = self.owners[name]
        if self.resources[owner.identity].drops != 1:
            raise Violation("drop-count-not-one")


def must_reject(action) -> None:
    try:
        action()
    except Violation:
        return
    raise AssertionError("el oráculo aceptó una secuencia inválida")


def main() -> None:
    model = Oracle()
    model.create("a")
    model.borrow_shared("a")
    model.borrow_shared("a")
    model.end_shared("a")
    model.end_shared("a")
    model.read("a")
    model.move("a", "b")
    must_reject(lambda: model.read("a"))
    must_reject(lambda: model.drop("a"))
    model.drop("b")
    model.assert_exactly_once("a")
    model.assert_exactly_once("b")
    must_reject(lambda: model.drop("b"))

    alias = Oracle()
    alias.create("x")
    alias.borrow_shared("x")
    must_reject(lambda: alias.borrow_mut("x"))
    must_reject(lambda: alias.move("x", "y"))
    alias.end_shared("x")
    alias.borrow_mut("x")
    must_reject(lambda: alias.read("x"))
    must_reject(lambda: alias.drop("x"))
    alias.end_mut("x")
    alias.drop("x")
    alias.assert_exactly_once("x")
    must_reject(lambda: alias.drop("x"))

    pair = Oracle()
    pair.create("left")
    pair.create("right")
    pair.borrow_mut("left")
    pair.read("right")
    pair.end_mut("left")
    pair.drop("left")
    pair.drop("right")
    pair.assert_exactly_once("left")
    pair.assert_exactly_once("right")
    print("Oráculo independiente: identidad, moves, préstamos y Drop superados.")


if __name__ == "__main__":
    main()
