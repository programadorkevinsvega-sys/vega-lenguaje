#include "../../src/runtime.h"
#include <assert.h>

int main(void) {
    lg_str literal = lg_lit("vega", 4);
    assert(literal.len == 4);
    assert(lg_str_eq(literal, lg_lit("vega", 4)));
    assert(!lg_str_eq(literal, lg_lit("Rust", 4)));

    lg_str owned = lg_clone_str(literal);
    assert(owned.heap == 0); /* Los literales no adquieren propiedad. */

    lg_str left = lg_lit("se", 2);
    lg_str right = lg_lit("guro", 4);
    lg_str joined = lg_str_concat(left, right);
    assert(joined.heap == 1);
    assert(joined.len == 6);
    assert(lg_str_eq(joined, lg_lit("seguro", 6)));

    lg_str copied = lg_clone_str(joined);
    assert(copied.heap == 1);
    assert(copied.ptr != joined.ptr);
    assert(lg_str_eq(copied, joined));

    lg_drop_str(&joined);
    lg_drop_str(&copied);
    assert(joined.heap == 0);
    assert(copied.heap == 0);

    uint64_t first_element_id = lg_dynamic_id_next();
    uint64_t second_element_id = lg_dynamic_id_next();
    assert(first_element_id != 0);
    assert(second_element_id != 0);
    assert(first_element_id != second_element_id);
    lg_dynamic_id_retire(&first_element_id);
    lg_dynamic_id_retire(&second_element_id);
    assert(first_element_id == 0);
    assert(second_element_id == 0);

    assert(lg_idiv(21, 3) == 7);
    assert(lg_imod(22, 5) == 2);
    return 0;
}
