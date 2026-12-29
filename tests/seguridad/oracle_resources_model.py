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
    aliases: dict[str, str] = field(default_factory=dict)
    collections: dict[str, list[str]] = field(default_factory=dict)
    next_element: int = 0

    def create(self, name: str) -> None:
        if name in self.owners or name in self.resources:
            raise Violation("identity-reused")
        self.resources[name] = Resource()
        self.owners[name] = Owner(name)

    def _resolve(self, name: str) -> str:
        seen: set[str] = set()
        while name in self.aliases:
            if name in seen:
                raise Violation("alias-cycle")
            seen.add(name)
            name = self.aliases[name]
        return name

    def create_alias(self, alias: str, target: str) -> None:
        if alias in self.owners or alias in self.aliases:
            raise Violation("alias-reused")
        self._owner(target)
        self.aliases[alias] = target

    def _owner(self, name: str) -> Owner:
        resolved = self._resolve(name)
        owner = self.owners.get(resolved)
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
        if source in self.aliases:
            raise Violation("move-through-alias")
        owner = self._owner(source)
        item = self.resources[owner.identity]
        if item.shared or item.mutable:
            raise Violation("move-while-borrowed")
        if target in self.owners:
            raise Violation("target-already-initialized")
        owner.state = "moved"
        self.owners[target] = Owner(owner.identity)

    def drop(self, name: str) -> None:
        if name in self.aliases:
            raise Violation("drop-through-alias")
        owner = self._owner(name)
        item = self.resources[owner.identity]
        if item.shared or item.mutable:
            raise Violation("drop-while-borrowed")
        if item.drops:
            raise Violation("double-drop")
        owner.state = "dropped"
        item.drops += 1

    def create_record(self, name: str, fields: tuple[str, ...]) -> None:
        self.create(name)
        for field_name in fields:
            key = f"{name}.{field_name}"
            if key in self.owners:
                raise Violation("projection-reused")
            self.resources[key] = Resource()
            self.owners[key] = Owner(key)

    def _projection(self, name: str) -> tuple[Owner, Resource]:
        owner = self._owner(name)
        return owner, self.resources[owner.identity]

    def move_field(self, parent: str, field_name: str, target: str) -> None:
        path = f"{parent}.{field_name}"
        self._owner(parent)
        field_owner, item = self._projection(path)
        if item.shared or item.mutable:
            raise Violation("move-while-borrowed")
        if target in self.owners:
            raise Violation("target-already-initialized")
        field_owner.state = "moved"
        self.owners[target] = Owner(field_owner.identity)

    def read_field(self, parent: str, field_name: str) -> None:
        self._owner(parent)
        self.read(f"{parent}.{field_name}")

    def reinitialize_field(self, parent: str, field_name: str) -> None:
        self._owner(parent)
        path = f"{parent}.{field_name}"
        previous = self.owners.get(path)
        if previous is None or previous.state != "moved":
            raise Violation("field-not-moved")
        generation = sum(key.startswith(path + "@") for key in self.resources)
        identity = f"{path}@{generation}"
        self.resources[identity] = Resource()
        self.owners[path] = Owner(identity)

    def create_collection(self, name: str) -> None:
        self.create(name)
        self.collections[name] = []

    def push_element(self, collection: str) -> str:
        self._owner(collection)
        identity = f"{collection}#element-{self.next_element}"
        self.next_element += 1
        self.resources[identity] = Resource()
        self.owners[identity] = Owner(identity)
        self.collections[collection].append(identity)
        return identity

    def remove_element(self, collection: str, identity: str) -> None:
        elements = self.collections.get(collection)
        if elements is None or identity not in elements:
            raise Violation("unknown-collection-element")
        elements.remove(identity)
        self.drop(identity)

    def clear_collection(self, collection: str) -> None:
        elements = self.collections.get(collection)
        if elements is None:
            raise Violation("unknown-collection")
        for identity in list(elements):
            self.drop(identity)
        elements.clear()

    def drop_collection(self, collection: str) -> None:
        self.clear_collection(collection)
        self.drop(collection)

    def drop_record(self, parent: str) -> None:
        self._owner(parent)
        prefix = parent + "."
        for path, owner in self.owners.items():
            if path.startswith(prefix) and owner.state == "live":
                item = self.resources[owner.identity]
                if item.shared or item.mutable or item.drops:
                    raise Violation("invalid-field-drop")
                owner.state = "dropped"
                item.drops += 1
        self.drop(parent)

    @staticmethod
    def branch_join(left: Oracle, right: Oracle) -> Oracle:
        joined = Oracle()
        for name in set(left.owners) | set(right.owners):
            a, b = left.owners.get(name), right.owners.get(name)
            if a is None or b is None:
                joined.owners[name] = Owner(
                    (a or b).identity, "maybe-valid"
                )
            elif a.identity != b.identity or a.state != b.state:
                joined.owners[name] = Owner(a.identity, "maybe-valid")
            else:
                joined.owners[name] = Owner(a.identity, a.state)
        identities = set(left.resources) | set(right.resources)
        for identity in identities:
            a, b = left.resources.get(identity), right.resources.get(identity)
            if a is None or b is None:
                joined.resources[identity] = a or b
            elif a != b:
                joined.resources[identity] = Resource(
                    max(a.shared, b.shared), a.mutable or b.mutable,
                    max(a.drops, b.drops),
                )
            else:
                joined.resources[identity] = Resource(a.shared, a.mutable, a.drops)
        return joined

    def assert_no_live_resources(self) -> None:
        for identity, item in self.resources.items():
            if item.drops != 1:
                raise Violation(f"resource-not-dropped-exactly-once:{identity}")

    def assert_exactly_once(self, name: str) -> None:
        owner = self.owners[name]
        if self.resources[owner.identity].drops != 1:
            raise Violation("drop-count-not-one")
