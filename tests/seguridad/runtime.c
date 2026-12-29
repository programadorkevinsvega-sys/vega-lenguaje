#define LG_TEST_MEMORY_ACCOUNTING
#include "../../src/runtime.h"
#include "../../src/runtime_list_i64.h"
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
    lg_drop_str(&joined); /* Drop repetido no vuelve a liberar. */
    lg_drop_str(&copied);
    assert(joined.heap == 0);
    assert(copied.heap == 0);

    /* Mover un String propietario invalida el origen antes de Drop. */
    lg_str movable = lg_str_concat(lg_lit("Vega ", 5), lg_lit("UTF-8", 5));
    const char *moved_buffer = movable.ptr;
    lg_str moved = lg_move_str(&movable);
    assert(movable.ptr == NULL && movable.len == 0 && movable.heap == 0);
    assert(moved.ptr == moved_buffer && moved.heap == 1 && moved.len == 10);
    assert(lg_str_eq(moved, lg_lit("Vega UTF-8", 10)));
    lg_drop_str(&movable); /* No libera el buffer transferido. */
    lg_drop_str(&movable); /* El origen movido sigue inerte. */
    lg_drop_str(&moved);
    lg_drop_str(&moved); /* El destino solo libera una vez. */

    /* La longitud es de bytes UTF-8, no de caracteres Unicode. */
    lg_str utf8 = lg_str_concat(lg_lit("A", 1), lg_lit("\xC3\xA9\xF0\x9F\x99\x82", 6));
    assert(utf8.len == 7);
    assert(memcmp(utf8.ptr, "A\xC3\xA9\xF0\x9F\x99\x82", 7) == 0);
    lg_drop_str(&utf8);

    uint64_t first_element_id = lg_dynamic_id_next();
    uint64_t second_element_id = lg_dynamic_id_next();
    assert(first_element_id != 0);
    assert(second_element_id != 0);
    assert(first_element_id != second_element_id);
    lg_dynamic_id_retire(&first_element_id);
    lg_dynamic_id_retire(&second_element_id);
    assert(first_element_id == 0);
    assert(second_element_id == 0);

    /* Un fallo de asignación no consume ni modifica los propietarios de entrada
     * y no publica un resultado parcialmente inicializado. */
    lg_str fail_left = lg_str_concat(lg_lit("izq", 3), lg_lit("", 0));
    lg_str fail_right = lg_str_concat(lg_lit("der", 3), lg_lit("", 0));
    const char *left_before = fail_left.ptr;
    const char *right_before = fail_right.ptr;
    lg_str failed_result = { (const char *)1, 99, 1 };
    lg_test_fail_next_allocation = true;
    assert(!lg_try_str_concat(fail_left, fail_right, &failed_result));
    assert(failed_result.ptr == NULL && failed_result.len == 0 && failed_result.heap == 0);
    assert(fail_left.ptr == left_before && fail_left.heap == 1 && fail_left.len == 3);
    assert(fail_right.ptr == right_before && fail_right.heap == 1 && fail_right.len == 3);
    assert(lg_str_eq(fail_left, lg_lit("izq", 3)));
    assert(lg_str_eq(fail_right, lg_lit("der", 3)));
    lg_drop_str(&fail_left);
    lg_drop_str(&fail_right);

    lg_str successful_result = { NULL, 0, 0 };
    assert(lg_try_str_concat(lg_lit("ok", 2), lg_lit("!", 1), &successful_result));
    assert(successful_result.heap == 1 && lg_str_eq(successful_result, lg_lit("ok!", 3)));
    lg_drop_str(&successful_result);

    /* El validador estructural de List[Int] debe ser O(1) en push:
     * 50.000 inserciones ejercitan el crecimiento amortizado bajo ASan/UBSan. */
    lg_list_i64 stress_list = { 0 };
    uint64_t created_before = lg_test_dynamic_ids_created;
    uint64_t retired_before = lg_test_dynamic_ids_retired;
    for (int64_t i = 0; i < 50000; i++) {
        lg_list_i64_push(&stress_list, i);
    }
    assert(stress_list.len == 50000);
    lg_list_i64_view stress_view = lg_list_i64_borrow(&stress_list);
    assert(lg_list_i64_at(stress_view, 0) == 0);
    assert(lg_list_i64_at(stress_view, 49999) == 49999);
    lg_list_i64_clear(&stress_list);
    assert(stress_list.len == 0);
    assert(lg_test_dynamic_ids_created - created_before == 50000);
    assert(lg_test_dynamic_ids_retired - retired_before == 50000);
    lg_list_i64_drop(&stress_list);
    assert(stress_list.ptr == NULL && stress_list.ids == NULL);

    assert(lg_idiv(21, 3) == 7);
    assert(lg_imod(22, 5) == 2);
    assert(lg_test_allocations == lg_test_frees);
    return 0;
}
