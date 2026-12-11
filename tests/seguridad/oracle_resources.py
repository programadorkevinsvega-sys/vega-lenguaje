#!/usr/bin/env python3
"""Oráculo de referencia independiente para ownership, préstamos y Drop.

Este modelo deliberadamente pequeño no importa código del compilador ni del
runtime. Sus reglas sirven como referencia para secuencias generadas y deben
ampliarse antes de certificar propiedades que aún no modela.
"""
from __future__ import annotations

from dataclasses import dataclass, field


class Violation(Exception):
    pass


@dataclass
class Resource:
    state: str = "live"
    shared: int = 0
    mutable: bool = False
    drops: int = 0


@dataclass
class Oracle:
    resources: dict[str, Resource] = field(default_factory=dict)

    def create(self, name: str) -> None:
        if name in self.resources:
            raise Violation("identity-reused")
        self.resources[name] = Resource()

    def _live(self, name: str) -> Resource:
        item = self.resources[name]
        if item.state != "live":
            raise Violation("not-live")
        return item

    def read(self, name: str) -> None:
        item = self._live(name)
        if item.mutable:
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
        item = self._live(source)
        if item.shared or item.mutable:
            raise Violation("move-while-borrowed")
        if target in self.resources:
            raise Violation("target-already-initialized")
        item.state = "moved"
        self.resources[target] = Resource()

    def drop(self, name: str) -> None:
        item = self._live(name)
        if item.shared or item.mutable:
            raise Violation("drop-while-borrowed")
        item.state = "dropped"
        item.drops += 1

    def assert_exactly_once(self, name: str) -> None:
        if self.resources[name].drops != 1:
            raise Violation("drop-count-not-one")


def must_reject(action) -> None:
    try:
        action()
    except Violation:
        return
    raise AssertionError("el oráculo aceptó una secuencia inválida")


def main() -> None:
    # Secuencia válida: dos lecturas, fin de préstamos, movimiento y un Drop.
    model = Oracle()
    model.create("a")
    model.borrow_shared("a")
    model.borrow_shared("a")
    model.end_shared("a")
    model.end_shared("a")
    model.read("a")
    model.move("a", "b")
    must_reject(lambda: model.read("a"))
    model.drop("b")
    model.assert_exactly_once("b")

    # Conflictos de aliasing, movimiento y destrucción.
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

    # Identidades independientes no comparten préstamos ni contadores.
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
    print("Oráculo independiente: movimientos, préstamos y Drop; casos válidos e inválidos superados.")


if __name__ == "__main__":
    main()
