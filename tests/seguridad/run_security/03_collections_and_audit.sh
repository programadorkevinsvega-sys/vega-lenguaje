echo "::group::Result y ? con Drop propietario en C/ASM"
result_source="tests/seguridad/positivos/result_try_c_asm.lang"
result_expected="tests/seguridad/positivos/result_try_c_asm.expected"
result_c="$work/result-try.c"
result_asm="$work/result-try.s"
"$compiler" --emit-c "$result_source" > "$result_c"
"$compiler" --emit-asm "$result_source" > "$result_asm"
cat > "$work/result-try-c-wrapper.c" <<EOF
#define LG_TEST_MEMORY_ACCOUNTING
#define main vega_result_try_main
#include "$result_c"
#undef main
int main(void) {
    int status = vega_result_try_main();
    printf("MEMORY_ALLOCATIONS=%zu\\n", lg_test_allocations);
    printf("MEMORY_FREES=%zu\\n", lg_test_frees);
    printf("MEMORY_LIVE=%lld\\n", (long long)lg_test_allocations - (long long)lg_test_frees);
    return status;
}
EOF
cc -std=gnu11 -Wall -Wextra -Werror -fsanitize=address,undefined \
  -fno-omit-frame-pointer -g "$work/result-try-c-wrapper.c" -o "$work/result-try-c-accounted"
ASAN_OPTIONS="detect_leaks=1:halt_on_error=1" timeout 30s "$work/result-try-c-accounted" > "$work/result-try-c.out"
cc -c "$result_asm" -o "$work/result-try.o"
objcopy --redefine-sym main=vega_result_try_main "$work/result-try.o" \
  "$work/result-try-accounted.o"
cat > "$work/result-try-asm-wrapper.c" <<'EOF'
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
static size_t allocations;
static size_t frees;
static int tracking;
void *__real_malloc(size_t size);
void __real_free(void *pointer);
extern int vega_result_try_main(void);
void *__wrap_malloc(size_t size) {
    void *pointer = __real_malloc(size);
    if (tracking && pointer) allocations++;
    return pointer;
}
void __wrap_free(void *pointer) {
    if (tracking && pointer) frees++;
    __real_free(pointer);
}
int main(void) {
    tracking = 1;
    int status = vega_result_try_main();
    tracking = 0;
    printf("MEMORY_ALLOCATIONS=%zu\n", allocations);
    printf("MEMORY_FREES=%zu\n", frees);
    printf("MEMORY_LIVE=%lld\n", (long long)allocations - (long long)frees);
    return status;
}
EOF
cc -std=gnu11 -Wall -Wextra -Werror -fsanitize=address,undefined \
  -fno-omit-frame-pointer -g "$work/result-try-accounted.o" \
  "$work/result-try-asm-wrapper.c" -Wl,--wrap=malloc -Wl,--wrap=free \
  -o "$work/result-try-asm-accounted"
ASAN_OPTIONS="detect_leaks=1:halt_on_error=1" timeout 30s "$work/result-try-asm-accounted" > "$work/result-try-asm.out"
for backend in c asm; do
  output="$work/result-try-$backend.out"
  if ! grep -Eq '^MEMORY_ALLOCATIONS=[1-9][0-9]*$' "$output" \
    || ! grep -Eq '^MEMORY_FREES=[1-9][0-9]*$' "$output" \
    || ! grep -Fxq "MEMORY_LIVE=0" "$output"; then
    echo "::error::Result/? $backend dejó recursos vivos o no midió destrucciones"
    cat "$output"
    exit 1
  fi
  grep -v '^MEMORY_' "$output" > "$work/result-try-$backend.program.out"
  if ! diff -u "$result_expected" "$work/result-try-$backend.program.out"; then
    echo "::error::Salida incorrecta de Result/? en $backend"
    exit 1
  fi
done
if ! diff -u "$work/result-try-c.program.out" "$work/result-try-asm.program.out"; then
  echo "::error::C y ASM divergen en Result/?"
  exit 1
fi
echo "Result[Int, Error], Result[Unit, Error], dos ? y Drop recursivo ejecutados; ambos backends balancearon recursos."
echo "::endgroup::"

echo "::group::List[Int] Resource SSA con IDs dinámicos y Drop"
list_source="tests/seguridad/positivos/resource_ssa_list_int.lang"
list_c="$work/resource-ssa-list-int.c"
list_wrapper="$work/resource-ssa-list-int-wrapper.c"
list_binary="$work/resource-ssa-list-int"
"$compiler" --emit-c "$list_source" > "$list_c"
cat > "$list_wrapper" <<EOF
#define LG_TEST_MEMORY_ACCOUNTING
#define main vega_resource_list_main
#include "$list_c"
#undef main
int main(void) {
    int status = vega_resource_list_main();
    lg_owned_list_i64 original = lg_owned_list_i64_init(lg_list_i64_new(0), 71, 19, 3);
    lg_owner_id expected_owner = original.owner;
    lg_owned_list_i64 returned = vega_relay(lg_owned_list_i64_move(&original));
    if (original.active != 0
        || returned.owner.function != expected_owner.function
        || returned.owner.index != expected_owner.index
        || returned.owner.kind != expected_owner.kind) {
        return 97;
    }
    lg_owned_list_i64_drop(&returned);
    long long live = (long long)lg_test_allocations - (long long)lg_test_frees;
    printf("LIST_IDS=%llu/%llu\\n",
        (unsigned long long)lg_test_dynamic_ids_created,
        (unsigned long long)lg_test_dynamic_ids_retired);
    printf("LIST_LIVE=%lld\\n", live);
    if (lg_test_dynamic_ids_created != 8 || lg_test_dynamic_ids_retired != 8 || live != 0) {
        return 98;
    }
    return status;
}
EOF
cc -std=gnu11 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-omit-frame-pointer -g "$list_wrapper" -o "$list_binary"
timeout 30s "$list_binary" > "$work/resource-ssa-list-int.out"
grep -v '^LIST_' "$work/resource-ssa-list-int.out" > "$work/resource-ssa-list-int.program.out"
if ! diff -u tests/seguridad/positivos/resource_ssa_list_int.expected "$work/resource-ssa-list-int.program.out"; then
  echo "::error::Salida incorrecta en List[Int] generado desde Resource SSA"
  exit 1
fi
if ! grep -Fxq "LIST_IDS=8/8" "$work/resource-ssa-list-int.out" || ! grep -Fxq "LIST_LIVE=0" "$work/resource-ssa-list-int.out"; then
  echo "::error::List[Int] dejó IDs dinámicos o almacenamiento sin retirar"
  cat "$work/resource-ssa-list-int.out"
  exit 1
fi
echo "List[Int] mantuvo sus IDs y liberó el almacenamiento exactamente una vez."
echo "::endgroup::"
