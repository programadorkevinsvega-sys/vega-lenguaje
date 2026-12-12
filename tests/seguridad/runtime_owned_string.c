#define LG_TEST_MEMORY_ACCOUNTING
#include "../../src/runtime.h"
#include <assert.h>

int main(void) {
    lg_str allocated = lg_str_concat(lg_lit("Vega ", 5), lg_lit("String", 6));
    lg_owner_id canonical = { 7u, 19u, 1u };
    lg_owned_str caller = lg_owned_str_init(allocated, canonical.function,
        canonical.index, canonical.kind);

    lg_str borrowed = lg_owned_str_borrow(&caller);
    assert(borrowed.len == 11);
    assert(lg_str_eq(borrowed, lg_lit("Vega String", 11)));

    lg_owned_str callee = lg_owned_str_move(&caller);
    assert(!caller.active);
    assert(caller.value.ptr == NULL && caller.value.len == 0);
    assert(caller.owner.function == 0 && caller.owner.index == 0 && caller.owner.kind == 0);
    assert(callee.active);
    assert(lg_owner_id_equal(callee.owner, canonical));

    lg_str callee_view = lg_owned_str_borrow(&callee);
    assert(lg_str_eq(callee_view, borrowed));
    assert(lg_owner_id_equal(callee.owner, canonical));

    lg_owned_str_drop(&caller);
    lg_owned_str_drop(&caller);
    assert(callee.active);
    lg_owned_str_drop(&callee);
    lg_owned_str_drop(&callee);
    assert(!callee.active);
    assert(callee.owner.function == 0 && callee.owner.index == 0 && callee.owner.kind == 0);
    assert(lg_test_allocations == 1);
    assert(lg_test_frees == 1);
    return 0;
}
