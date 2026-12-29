#!/usr/bin/env python3
"""Compatibilidad del oráculo independiente de recursos Vega."""

from oracle_resources_model import Oracle, Owner, Resource, Violation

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
    alias.create_alias("indirect", "x")
    alias.create_alias("indirect_twice", "indirect")
    alias.borrow_shared("indirect_twice")
    must_reject(lambda: alias.move("x", "moved_while_indirectly_borrowed"))
    alias.end_shared("indirect_twice")
    must_reject(lambda: alias.move("indirect", "moved_through_alias"))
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
    projected = Oracle()
    projected.create_record("packet", ("header", "payload"))
    projected.move_field("packet", "payload", "owned_payload")
    must_reject(lambda: projected.read_field("packet", "payload"))
    projected.read_field("packet", "header")
    projected.drop("owned_payload")
    projected.reinitialize_field("packet", "payload")
    projected.read_field("packet", "payload")
    projected.drop_record("packet")
    projected.assert_exactly_once("packet")
    projected.assert_exactly_once("packet.header")
    projected.assert_exactly_once("owned_payload")
    projected.assert_no_live_resources()

    repeated = Oracle()
    for index in range(12):
        name = f"iteration-{index}"
        repeated.create(name)
        repeated.create_alias(f"alias-{index}", name)
        repeated.create_alias(f"nested-alias-{index}", f"alias-{index}")
        repeated.borrow_shared(f"nested-alias-{index}")
        must_reject(lambda n=name: repeated.drop(n))
        repeated.end_shared(f"alias-{index}")
        repeated.drop(name)
    repeated.assert_no_live_resources()

    dynamic = Oracle()
    dynamic.create_collection("list")
    list_items = [dynamic.push_element("list") for _ in range(5)]
    dynamic.clear_collection("list")
    dynamic.drop_collection("list")
    dynamic.create_collection("map")
    map_items = [dynamic.push_element("map") for _ in range(4)]
    dynamic.remove_element("map", map_items[0])
    dynamic.clear_collection("map")
    dynamic.drop_collection("map")
    dynamic.assert_no_live_resources()

    left_drop, right_drop = Oracle(), Oracle()
    left_drop.create("path-resource")
    right_drop.create("path-resource")
    left_drop.drop("path-resource")
    right_drop.drop("path-resource")
    left_drop.assert_no_live_resources()
    right_drop.assert_no_live_resources()
    Oracle.branch_join(left_drop, right_drop).assert_no_live_resources()

    left_path = Oracle()
    right_path = Oracle()
    left_path.create("branch_value")
    right_path.create("branch_value")
    left_path.move("branch_value", "branch_target")
    joined = Oracle.branch_join(left_path, right_path)
    must_reject(lambda: joined.read("branch_value"))

    loop = Oracle()
    loop.create("loop_resource")
    loop.borrow_shared("loop_resource")
    must_reject(lambda: loop.move("loop_resource", "loop_moved"))
    loop.end_shared("loop_resource")
    loop.move("loop_resource", "loop_moved")
    loop.drop("loop_moved")
    loop.assert_exactly_once("loop_resource")

    print("Oráculo independiente: identidad, moves, préstamos y Drop superados.")


if __name__ == "__main__":
    main()
