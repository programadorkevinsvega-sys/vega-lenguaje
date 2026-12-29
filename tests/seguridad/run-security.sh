#!/usr/bin/env bash
set -euo pipefail

compiler="./target/debug/lenguaje"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

if [[ ! -x "$compiler" ]]; then
  echo "::error::No existe el compilador Vega: $compiler"
  exit 1
fi

export ASAN_OPTIONS="detect_leaks=1:halt_on_error=1"
export UBSAN_OPTIONS="halt_on_error=1:print_stacktrace=1"

compile_sanitized() {
  local source="$1" name="$2"
  local generated="$work/$name.c" binary="$work/$name"
  if ! "$compiler" --emit-c "$source" > "$generated"; then
    echo "::error::Vega rechazó el fixture positivo: $source"
    return 1
  fi
  cc -std=gnu11 -Wall -Wextra -Werror \
    -fsanitize=address,undefined -fno-omit-frame-pointer -g \
    "$generated" -o "$binary"
  printf '%s\n' "$binary"
}

echo "::group::Pruebas unitarias del reducer estructural y oráculos"
python3 -m unittest discover -s tests/seguridad -p 'test_*.py' -v
echo "::endgroup::"

echo "::group::Oráculo independiente de movimientos, préstamos y Drop"
python3 tests/seguridad/oracle_resources.py
echo "::endgroup::"

echo "::group::Contabilidad de String Resource SSA entre funciones"
string_source="tests/seguridad/positivos/resource_ssa_string_transfer.lang"
string_c="$work/resource-ssa-string.c"
string_wrapper="$work/resource-ssa-string-wrapper.c"
string_binary="$work/resource-ssa-string-accounted"
"$compiler" --emit-c "$string_source" > "$string_c"
cat > "$string_wrapper" <<EOF
#define LG_TEST_MEMORY_ACCOUNTING
#define main vega_resource_string_main
#include "$string_c"
#undef main
int main(void) {
    int status = vega_resource_string_main();
    long long live = (long long)lg_test_allocations - (long long)lg_test_frees;
    printf("MEMORY_ALLOCATIONS=%zu\\n", lg_test_allocations);
    printf("MEMORY_FREES=%zu\\n", lg_test_frees);
    printf("MEMORY_LIVE=%lld\\n", live);
    return status;
}
EOF
cc -std=gnu11 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-omit-frame-pointer -g "$string_wrapper" -o "$string_binary"
timeout 30s "$string_binary" > "$work/resource-ssa-string.out"
if ! grep -Fxq "MEMORY_ALLOCATIONS=6" "$work/resource-ssa-string.out" || ! grep -Fxq "MEMORY_FREES=6" "$work/resource-ssa-string.out" || ! grep -Fxq "MEMORY_LIVE=0" "$work/resource-ssa-string.out"; then
  echo "::error::Resource SSA String no liberó exactamente una vez cada buffer asignado"
  cat "$work/resource-ssa-string.out"
  exit 1
fi
grep -v '^MEMORY_' "$work/resource-ssa-string.out" > "$work/resource-ssa-string.program.out"
if ! diff -u tests/seguridad/positivos/resource_ssa_string_transfer.expected "$work/resource-ssa-string.program.out"; then
  echo "::error::Salida incorrecta en transferencia String entre funciones"
  exit 1
fi
echo "OwnerId, own/return y Drop balanceados en C generado desde Resource SSA."
echo "::endgroup::"

echo "::group::Certificación diferencial C/ASM de String"
"$compiler" --build --backend=c -o "$work/resource-ssa-string-c" "$string_source"
"$compiler" --build --backend=asm -o "$work/resource-ssa-string-asm" "$string_source"
timeout 30s "$work/resource-ssa-string-c" > "$work/resource-ssa-string-c.out"
timeout 30s "$work/resource-ssa-string-asm" > "$work/resource-ssa-string-asm.out"
if ! diff -u "$work/resource-ssa-string-c.out" "$work/resource-ssa-string-asm.out"; then
  echo "::error::C y ASM divergen para el mismo programa String"
  exit 1
fi
if ! diff -u tests/seguridad/positivos/resource_ssa_string_transfer.expected "$work/resource-ssa-string-asm.out"; then
  echo "::error::Salida incorrecta en la ejecución String de ASM"
  exit 1
fi

sanitized_string_binary="$(compile_sanitized "$string_source" resource-ssa-string-c-sanitized)"
timeout 30s "$sanitized_string_binary" > "$work/resource-ssa-string-c-sanitized.out"
if ! diff -u tests/seguridad/positivos/resource_ssa_string_transfer.expected "$work/resource-ssa-string-c-sanitized.out"; then
  echo "::error::La ejecución C de String bajo ASan/UBSan diverge del resultado esperado"
  exit 1
fi

string_asm="$work/resource-ssa-string.s"
string_asm_object="$work/resource-ssa-string.o"
string_asm_accounted_object="$work/resource-ssa-string-accounted.o"
"$compiler" --emit-asm "$string_source" > "$string_asm"
cc -c "$string_asm" -o "$string_asm_object"
cp "$string_asm_object" "$string_asm_accounted_object"
objcopy --redefine-sym main=vega_resource_string_main "$string_asm_accounted_object"
cat > "$work/resource-ssa-string-asm-wrapper.c" <<'EOF'
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>

static size_t allocations;
static size_t frees;
static int tracking;
static int fail_next;

void *__real_malloc(size_t size);
void __real_free(void *pointer);
extern int vega_resource_string_main(void);

void *__wrap_malloc(size_t size) {
    if (tracking && fail_next) {
        fail_next = 0;
        return NULL;
    }
    void *pointer = __real_malloc(size);
    if (tracking && pointer) allocations++;
    return pointer;
}

void __wrap_free(void *pointer) {
    if (tracking && pointer) frees++;
    __real_free(pointer);
}

int main(void) {
    setvbuf(stdout, NULL, _IONBF, 0);
    fail_next = getenv("VEGA_TEST_FAIL_ALLOC") != NULL;
    tracking = 1;
    int status = vega_resource_string_main();
    tracking = 0;
    printf("MEMORY_ALLOCATIONS=%zu\n", allocations);
    printf("MEMORY_FREES=%zu\n", frees);
    printf("MEMORY_LIVE=%lld\n", (long long)allocations - (long long)frees);
    return status;
}
EOF
cc -std=gnu11 -Wall -Wextra -Werror \
  "$string_asm_accounted_object" "$work/resource-ssa-string-asm-wrapper.c" \
  -Wl,--wrap=malloc -Wl,--wrap=free -o "$work/resource-ssa-string-asm-accounted"
timeout 30s "$work/resource-ssa-string-asm-accounted" > "$work/resource-ssa-string-asm-accounted.out"
if ! grep -Fxq "MEMORY_ALLOCATIONS=6" "$work/resource-ssa-string-asm-accounted.out" \
  || ! grep -Fxq "MEMORY_FREES=6" "$work/resource-ssa-string-asm-accounted.out" \
  || ! grep -Fxq "MEMORY_LIVE=0" "$work/resource-ssa-string-asm-accounted.out"; then
  echo "::error::ASM String no liberó exactamente una vez cada buffer asignado"
  cat "$work/resource-ssa-string-asm-accounted.out"
  exit 1
fi
grep -v '^MEMORY_' "$work/resource-ssa-string-asm-accounted.out" > "$work/resource-ssa-string-asm-accounted-program.out"
if ! diff -u tests/seguridad/positivos/resource_ssa_string_transfer.expected "$work/resource-ssa-string-asm-accounted-program.out"; then
  echo "::error::La salida ASM instrumentada difiere del resultado esperado"
  exit 1
fi

cc -fsanitize=address,undefined -fno-omit-frame-pointer -g \
  "$string_asm_object" -o "$work/resource-ssa-string-asm-sanitized"
timeout 30s "$work/resource-ssa-string-asm-sanitized" > "$work/resource-ssa-string-asm-sanitized.out"
if ! diff -u tests/seguridad/positivos/resource_ssa_string_transfer.expected "$work/resource-ssa-string-asm-sanitized.out"; then
  echo "::error::La ejecución ASM con runtimes de sanitización difiere del resultado esperado"
  exit 1
fi

cat > "$work/resource-ssa-string-c-failure.c" <<EOF
#include <stddef.h>
#include <stdlib.h>
#define main vega_resource_string_main
#include "$string_c"
#undef main
static int fail_next;
void *__real_malloc(size_t size);
void *__wrap_malloc(size_t size) {
    if (fail_next) {
        fail_next = 0;
        return NULL;
    }
    return __real_malloc(size);
}
int main(void) {
    fail_next = 1;
    return vega_resource_string_main();
}
EOF
cc -std=gnu11 -Wall -Wextra -Werror \
  "$work/resource-ssa-string-c-failure.c" -Wl,--wrap=malloc \
  -o "$work/resource-ssa-string-c-failure"
if timeout 15s "$work/resource-ssa-string-c-failure" \
  > "$work/resource-ssa-string-c-failure.out" \
  2> "$work/resource-ssa-string-c-failure.err"; then
  string_c_failure_status=0
else
  string_c_failure_status=$?
fi
if [[ "$string_c_failure_status" -ne 101 ]] \
  || ! grep -Fxq "panic: fallo al concatenar String" "$work/resource-ssa-string-c-failure.err" \
  || [[ -s "$work/resource-ssa-string-c-failure.out" ]]; then
  echo "::error::C no informó correctamente el fallo de asignación String"
  cat "$work/resource-ssa-string-c-failure.err"
  exit 1
fi

if VEGA_TEST_FAIL_ALLOC=1 timeout 15s "$work/resource-ssa-string-asm-accounted" \
  > "$work/resource-ssa-string-asm-failure.out" \
  2> "$work/resource-ssa-string-asm-failure.err"; then
  string_asm_failure_status=0
else
  string_asm_failure_status=$?
fi
if [[ "$string_asm_failure_status" -ne 101 ]] \
  || ! grep -Fxq "panic: fallo al concatenar String" "$work/resource-ssa-string-asm-failure.err" \
  || [[ -s "$work/resource-ssa-string-asm-failure.out" ]]; then
  echo "::error::ASM no informó correctamente el fallo de asignación String"
  cat "$work/resource-ssa-string-asm-failure.err"
  exit 1
fi
echo "C/ASM equivalentes; 6 asignaciones liberadas; ASan/UBSan C y fallos de asignación verificados."
echo "::endgroup::"

echo "::group::Struct propietario: construcción, movimiento parcial y Drop C/ASM"
struct_source="tests/seguridad/positivos/movimiento_parcial_campos.lang"
struct_expected="tests/seguridad/positivos/movimiento_parcial_campos.expected"
struct_c="$work/owner-struct.c"
struct_asm="$work/owner-struct.s"
"$compiler" --emit-c "$struct_source" > "$struct_c"
"$compiler" --emit-asm "$struct_source" > "$struct_asm"

cat > "$work/owner-struct-c-wrapper.c" <<EOF
#define LG_TEST_MEMORY_ACCOUNTING
#define main vega_owner_struct_main
#include "$struct_c"
#undef main
int main(void) {
    int status = vega_owner_struct_main();
    long long live = (long long)lg_test_allocations - (long long)lg_test_frees;
    printf("MEMORY_ALLOCATIONS=%zu\\n", lg_test_allocations);
    printf("MEMORY_FREES=%zu\\n", lg_test_frees);
    printf("MEMORY_LIVE=%lld\\n", live);
    return status;
}
EOF
cc -std=gnu11 -Wall -Wextra -Werror -fsanitize=address,undefined \
  -fno-omit-frame-pointer -g "$work/owner-struct-c-wrapper.c" -o "$work/owner-struct-c-accounted"
timeout 30s "$work/owner-struct-c-accounted" > "$work/owner-struct-c.out"
if ! grep -Fxq "MEMORY_ALLOCATIONS=6" "$work/owner-struct-c.out" \
  || ! grep -Fxq "MEMORY_FREES=6" "$work/owner-struct-c.out" \
  || ! grep -Fxq "MEMORY_LIVE=0" "$work/owner-struct-c.out"; then
  echo "::error::Struct propietario C no destruyó exactamente una vez cada String"
  cat "$work/owner-struct-c.out"
  exit 1
fi
grep -v '^MEMORY_' "$work/owner-struct-c.out" > "$work/owner-struct-c.program.out"
if ! diff -u "$struct_expected" "$work/owner-struct-c.program.out"; then
  echo "::error::Salida C incorrecta para movimientos parciales de Struct"
  exit 1
fi

cc -c "$struct_asm" -o "$work/owner-struct.o"
objcopy --redefine-sym main=vega_owner_struct_main "$work/owner-struct.o" \
  "$work/owner-struct-accounted.o"
cat > "$work/owner-struct-asm-wrapper.c" <<'EOF'
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
static size_t allocations;
static size_t frees;
static int tracking;
void *__real_malloc(size_t size);
void __real_free(void *pointer);
extern int vega_owner_struct_main(void);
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
    int status = vega_owner_struct_main();
    tracking = 0;
    printf("MEMORY_ALLOCATIONS=%zu\n", allocations);
    printf("MEMORY_FREES=%zu\n", frees);
    printf("MEMORY_LIVE=%lld\n", (long long)allocations - (long long)frees);
    return status;
}
EOF
cc -std=gnu11 -Wall -Wextra -Werror "$work/owner-struct-accounted.o" \
  "$work/owner-struct-asm-wrapper.c" -Wl,--wrap=malloc -Wl,--wrap=free \
  -o "$work/owner-struct-asm-accounted"
timeout 30s "$work/owner-struct-asm-accounted" > "$work/owner-struct-asm.out"
if ! grep -Fxq "MEMORY_ALLOCATIONS=6" "$work/owner-struct-asm.out" \
  || ! grep -Fxq "MEMORY_FREES=6" "$work/owner-struct-asm.out" \
  || ! grep -Fxq "MEMORY_LIVE=0" "$work/owner-struct-asm.out"; then
  echo "::error::Struct propietario ASM no destruyó exactamente una vez cada String"
  cat "$work/owner-struct-asm.out"
  exit 1
fi
grep -v '^MEMORY_' "$work/owner-struct-asm.out" > "$work/owner-struct-asm.program.out"
if ! diff -u "$struct_expected" "$work/owner-struct-asm.program.out"; then
  echo "::error::Salida ASM incorrecta para movimientos parciales de Struct"
  exit 1
fi
echo "Struct propietario: C/ASM ejecutados; 6 buffers liberados, 0 vivos tras move/reinit/drop."
echo "::endgroup::"

echo "::group::From resuelto en IR y propagado por ? en C/ASM"
from_source="tests/seguridad/positivos/result_from_c_asm.lang"
from_expected="tests/seguridad/positivos/result_from_c_asm.expected"
"$compiler" --build --backend=c -o "$work/result-from-c" "$from_source"
"$compiler" --build --backend=asm -o "$work/result-from-asm" "$from_source"
"$compiler" --emit-c "$from_source" > "$work/result-from.c"
"$compiler" --emit-asm "$from_source" > "$work/result-from.s"
cat > "$work/result-from-c-wrapper.c" <<EOF
#define LG_TEST_MEMORY_ACCOUNTING
#define main vega_result_from_main
#include "$work/result-from.c"
#undef main
int main(void) {
    int status = vega_result_from_main();
    printf("MEMORY_ALLOCATIONS=%zu\\n", lg_test_allocations);
    printf("MEMORY_FREES=%zu\\n", lg_test_frees);
    printf("MEMORY_LIVE=%lld\\n", (long long)lg_test_allocations - (long long)lg_test_frees);
    return status;
}
EOF
cc -std=gnu11 -Wall -Wextra -Werror -fsanitize=address,undefined \
  -fno-omit-frame-pointer -g "$work/result-from-c-wrapper.c" -o "$work/result-from-c-accounted"
ASAN_OPTIONS="detect_leaks=1:halt_on_error=1" timeout 30s "$work/result-from-c-accounted" > "$work/result-from-c.out"
cc -c "$work/result-from.s" -o "$work/result-from.o"
objcopy --redefine-sym main=vega_result_from_main "$work/result-from.o" "$work/result-from-accounted.o"
cat > "$work/result-from-asm-wrapper.c" <<'EOF'
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
static size_t allocations;
static size_t frees;
static int tracking;
void *__real_malloc(size_t size);
void __real_free(void *pointer);
extern int vega_result_from_main(void);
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
    int status = vega_result_from_main();
    tracking = 0;
    printf("MEMORY_ALLOCATIONS=%zu\n", allocations);
    printf("MEMORY_FREES=%zu\n", frees);
    printf("MEMORY_LIVE=%lld\n", (long long)allocations - (long long)frees);
    return status;
}
EOF
cc -std=gnu11 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-omit-frame-pointer -g \
  "$work/result-from-accounted.o" "$work/result-from-asm-wrapper.c" \
  -Wl,--wrap=malloc -Wl,--wrap=free -o "$work/result-from-asm-accounted"
ASAN_OPTIONS="detect_leaks=1:halt_on_error=1" timeout 30s "$work/result-from-asm-accounted" > "$work/result-from-asm.out"
for backend in c asm; do
  output="$work/result-from-$backend.out"
  if ! grep -Eq '^MEMORY_ALLOCATIONS=[1-9][0-9]*$' "$output" \
    || ! grep -Eq '^MEMORY_FREES=[1-9][0-9]*$' "$output" \
    || ! grep -Fxq "MEMORY_LIVE=0" "$output"; then
    echo "::error::From/? $backend dejó recursos vivos o no midió destrucciones"
    cat "$output"
    exit 1
  fi
  grep -v '^MEMORY_' "$output" > "$work/result-from-$backend.program.out"
  if ! diff -u "$from_expected" "$work/result-from-$backend.program.out"; then
    echo "::error::Salida $backend incorrecta para From y ?"
    exit 1
  fi
done
if ! diff -u "$work/result-from-c.program.out" "$work/result-from-asm.program.out"; then
  echo "::error::C y ASM divergen para From y ?"
  exit 1
fi
if ! diff -u "$from_expected" "$work/result-from-c.program.out"; then
  echo "::error::Salida C incorrecta para From y ?"
  exit 1
fi
echo "From/? C y ASM: salida idéntica, contadores balanceados y 0 recursos vivos."
echo "::endgroup::"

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

echo "::group::Map rechaza valores fuera del subconjunto Resource SSA C"
map_source="tests/seguridad/negativos/resource_ssa_map_unsupported.lang"
if "$compiler" --emit-c "$map_source" > "$work/unsupported-map.c" 2> "$work/unsupported-map.err"; then
  echo "::error::Map[String, Float] se aceptó fuera del subconjunto verificado"
  exit 1
fi
if ! grep -Fq "Map value type" "$work/unsupported-map.err" \
  || ! grep -Fq "sin fallback al AST" "$work/unsupported-map.err"; then
  echo "::error::Map[String, Float] no produjo el rechazo Resource SSA esperado"
  cat "$work/unsupported-map.err"
  exit 1
fi
echo "Map[String, Float] sigue rechazado; los Map soportados no se bloquean globalmente."
echo "::endgroup::"

echo "::group::Auditoría generativa de programas aceptados en C y ASM"
python3 tests/seguridad/audit_accepted_backends.py
echo "::endgroup::"

echo "::group::Equivalencia diferencial C/ASM en fixture escalar admitido"
scalar_source="tests/fixtures/asm/scalars.lang"
"$compiler" --build --backend=c -o "$work/scalars-c" "$scalar_source"
"$compiler" --build --backend=asm -o "$work/scalars-asm" "$scalar_source"
timeout 15s "$work/scalars-c" > "$work/scalars-c.out"
timeout 15s "$work/scalars-asm" > "$work/scalars-asm.out"
if ! diff -u "$work/scalars-c.out" "$work/scalars-asm.out"; then
  echo "::error::C y ASM divergen para el mismo programa Vega admitido"
  exit 1
fi
echo "C/ASM equivalentes para el subconjunto escalar compartido."
echo "::endgroup::"

echo "::group::Promoción controlada y reproducción de regresiones"
python3 tests/seguridad/test_regression_pipeline.py
echo "::endgroup::"

echo "::group::Reejecución del corpus de regresiones"
python3 tests/seguridad/replay_regressions.py
echo "::endgroup::"

echo "::group::Fuzz diferencial de lexer, parser, typeck y checker"
python3 tests/seguridad/fuzz_differential.py
echo "::endgroup::"

echo "::group::Reproducción de regresiones estructurales"
python3 tests/seguridad/regression_replay.py
echo "::endgroup::"

echo "::group::Generación compleja de structs, colecciones y préstamos"
python3 tests/seguridad/generative_complex_ownership.py
echo "::endgroup::"

echo "::group::Pruebas generativas deterministas de ownership"
python3 tests/seguridad/generative_ownership.py
echo "::endgroup::"

echo "::group::Pruebas negativas de ownership y préstamos"
negative_count=0
for source in tests/seguridad/negativos/*.lang; do
  [[ -f "$source" ]] || {
    echo "::error::No hay fixtures negativos"
    exit 1
  }
  if "$compiler" --build -o "$work/negative" "$source" >"$work/negative.out" 2>"$work/negative.err"; then
    echo "::error::$source debía ser rechazado por Vega, pero fue aceptado"
    cat "$work/negative.out"
    exit 1
  fi
  echo "Rechazado correctamente: $source"
  negative_count=$((negative_count + 1))
done
[[ "$negative_count" -ge 3 ]] || {
  echo "::error::Cobertura negativa incompleta: se esperaban al menos 3 casos"
  exit 1
}
echo "::endgroup::"



echo "::group::Pruebas positivas de préstamos, Option, Result y colecciones"
positive_count=0
for source in tests/seguridad/positivos/*.lang; do
  [[ -f "$source" ]] || {
    echo "::error::No hay fixtures positivos"
    exit 1
  }
  name="$(basename "$source" .lang)"
  binary="$(compile_sanitized "$source" "positive-$name")"
  timeout 30s "$binary" > "$work/positive-$name.out"
  expected="tests/seguridad/positivos/$name.expected"
  if [[ ! -f "$expected" ]]; then
    echo "::error::Falta el resultado esperado para $source"
    exit 1
  fi
  if ! diff -u "$expected" "$work/positive-$name.out"; then
    echo "::error::Salida inesperada en $source"
    exit 1
  fi
  echo "Positivo ASan/UBSan correcto: $source"
  positive_count=$((positive_count + 1))
done
[[ "$positive_count" -ge 4 ]] || {
  echo "::error::Cobertura positiva incompleta"
  exit 1
}
echo "::endgroup::"



echo "::group::Contabilidad exacta de asignaciones y liberaciones"
accounted_source="tests/seguridad/positivos/destruccion_caminos.lang"
accounted_c="$work/destruction-accounted.c"
accounted_wrapper="$work/destruction-wrapper.c"
accounted_binary="$work/destruction-accounted"
"$compiler" --emit-c "$accounted_source" > "$accounted_c"
cat > "$accounted_wrapper" <<EOF
#define main vega_user_main
#include "$accounted_c"
#undef main
int main(void) {
    int status = vega_user_main();
    long long live = (long long)lg_test_allocations - (long long)lg_test_frees;
    printf("MEMORY_LIVE=%lld\n", live);
    return status ? status : (live == 0 ? 0 : 91);
}
EOF
cc -std=gnu11 -Wall -Wextra -Werror -DLG_TEST_MEMORY_ACCOUNTING -fsanitize=address,undefined -fno-omit-frame-pointer -g -I ./src "$accounted_wrapper" -o "$accounted_binary"
timeout 30s "$accounted_binary" > "$work/destruction-accounted.out"
if ! grep -Fxq "MEMORY_LIVE=0" "$work/destruction-accounted.out"; then
  echo "::error::El contador detectó recursos sin liberar o liberaciones desbalanceadas"
  cat "$work/destruction-accounted.out"
  exit 1
fi
sed '$d' "$work/destruction-accounted.out" > "$work/destruction-accounted.program.out"
if ! diff -u tests/seguridad/positivos/destruccion_caminos.expected "$work/destruction-accounted.program.out"; then
  echo "::error::La salida del fixture de destrucción cambió bajo contabilidad"
  exit 1
fi
echo "Asignaciones y liberaciones balanceadas en retornos, ?, ramas, structs, List y Map."
echo "::endgroup::"

echo "::group::Contabilidad C/ASM de malloc, calloc, realloc y free"
memory_source="tests/seguridad/positivos/estres_colecciones.lang"
memory_expected="tests/seguridad/positivos/estres_colecciones.expected"
memory_c="$work/collections-accounted.c"
memory_asm="$work/collections-accounted.s"
memory_object="$work/collections-accounted.o"
memory_wrapper="$work/collections-accounting-wrapper.c"
"$compiler" --emit-c "$memory_source" > "$memory_c"
"$compiler" --emit-asm "$memory_source" > "$memory_asm"
cc -c "$memory_asm" -o "$memory_object"
objcopy --redefine-sym main=vega_user_main "$memory_object"
cat > "$memory_wrapper" <<'EOF'
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { TRACK_CAPACITY = 1 << 19 };
static void *tracked[TRACK_CAPACITY];
static unsigned char states[TRACK_CAPACITY];
static int tracking;
static size_t allocations;
static size_t frees;
static size_t invalid;
extern int vega_user_main(void);
void *__real_malloc(size_t);
void *__real_calloc(size_t, size_t);
void *__real_realloc(void *, size_t);
void __real_free(void *);

static size_t slot_for(const void *pointer) {
    uintptr_t value = (uintptr_t)pointer >> 3;
    value ^= value >> 17;
    value *= UINT64_C(0xed5ad4bb);
    value ^= value >> 11;
    return (size_t)value & (TRACK_CAPACITY - 1);
}
static int add_pointer(void *pointer) {
    size_t first_tombstone = TRACK_CAPACITY;
    size_t slot = slot_for(pointer);
    for (size_t n = 0; n < TRACK_CAPACITY; n++, slot = (slot + 1) & (TRACK_CAPACITY - 1)) {
        if (states[slot] == 1 && tracked[slot] == pointer) return 0;
        if (states[slot] == 2 && first_tombstone == TRACK_CAPACITY) first_tombstone = slot;
        if (states[slot] == 0) {
            if (first_tombstone != TRACK_CAPACITY) slot = first_tombstone;
            states[slot] = 1;
            tracked[slot] = pointer;
            return 1;
        }
    }
    if (first_tombstone != TRACK_CAPACITY) {
        states[first_tombstone] = 1;
        tracked[first_tombstone] = pointer;
        return 1;
    }
    return 0;
}
static size_t find_pointer(const void *pointer) {
    size_t slot = slot_for(pointer);
    for (size_t n = 0; n < TRACK_CAPACITY; n++, slot = (slot + 1) & (TRACK_CAPACITY - 1)) {
        if (states[slot] == 0) return TRACK_CAPACITY;
        if (states[slot] == 1 && tracked[slot] == pointer) return slot;
    }
    return TRACK_CAPACITY;
}
void *__wrap_malloc(size_t size) {
    void *pointer = __real_malloc(size);
    if (tracking && pointer && !add_pointer(pointer)) invalid++;
    if (tracking && pointer) allocations++;
    return pointer;
}
void *__wrap_calloc(size_t count, size_t size) {
    void *pointer = __real_calloc(count, size);
    if (tracking && pointer && !add_pointer(pointer)) invalid++;
    if (tracking && pointer) allocations++;
    return pointer;
}
void *__wrap_realloc(void *old_pointer, size_t size) {
    size_t old_slot = TRACK_CAPACITY;
    if (tracking && old_pointer) {
        old_slot = find_pointer(old_pointer);
        if (old_slot == TRACK_CAPACITY) invalid++;
    }
    void *pointer = __real_realloc(old_pointer, size);
    if (!tracking) return pointer;
    if (old_pointer && old_slot == TRACK_CAPACITY) return pointer;
    if (size == 0) {
        if (old_pointer && old_slot != TRACK_CAPACITY) {
            states[old_slot] = 2;
            tracked[old_slot] = NULL;
            frees++;
        }
        return pointer;
    }
    if (!pointer) return NULL;
    if (!old_pointer) {
        if (!add_pointer(pointer)) invalid++;
        allocations++;
    } else {
        states[old_slot] = 2;
        tracked[old_slot] = NULL;
        if (!add_pointer(pointer)) invalid++;
    }
    return pointer;
}
void __wrap_free(void *pointer) {
    if (tracking && pointer) {
        size_t slot = find_pointer(pointer);
        if (slot == TRACK_CAPACITY) invalid++;
        else {
            states[slot] = 2;
            tracked[slot] = NULL;
            frees++;
        }
    }
    __real_free(pointer);
}
int main(void) {
    tracking = 1;
    int status = vega_user_main();
    tracking = 0;
    size_t live = 0;
    for (size_t i = 0; i < TRACK_CAPACITY; i++) live += states[i] == 1;
    printf("MEMORY_ALLOCATIONS=%zu\nMEMORY_FREES=%zu\nMEMORY_LIVE=%zu\nMEMORY_INVALID=%zu\n",
           allocations, frees, live, invalid);
    return status ? status : (live == 0 && invalid == 0 ? 0 : 92);
}
EOF
cc -std=gnu11 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-omit-frame-pointer -g \
  -Dmain=vega_user_main "$memory_c" -c -o "$work/collections-c.o"
cc -std=gnu11 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-omit-frame-pointer -g \
  "$work/collections-c.o" "$memory_wrapper" -Wl,--wrap=malloc -Wl,--wrap=calloc \
  -Wl,--wrap=realloc -Wl,--wrap=free -o "$work/collections-c-accounted"
cc -std=gnu11 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-omit-frame-pointer -g \
  "$memory_object" "$memory_wrapper" -Wl,--wrap=malloc -Wl,--wrap=calloc \
  -Wl,--wrap=realloc -Wl,--wrap=free -o "$work/collections-asm-accounted"
for backend in c asm; do
  output="$work/collections-$backend-accounted.out"
  if ! timeout 60s "$work/collections-$backend-accounted" > "$output"; then
    echo "::error::Falló la contabilidad de memoria en $backend"
    cat "$output"
    exit 1
  fi
  grep -Fxq "MEMORY_LIVE=0" "$output"
  grep -Fxq "MEMORY_INVALID=0" "$output"
  grep -v '^MEMORY_' "$output" > "$work/collections-$backend-program.out"
  diff -u "$memory_expected" "$work/collections-$backend-program.out"
done
sed -n '/^MEMORY_/p' "$work/collections-c-accounted.out" > "$work/collections-c-memory.out"
sed -n '/^MEMORY_/p' "$work/collections-asm-accounted.out" > "$work/collections-asm-memory.out"
echo "C: $(tr '\n' ' ' < "$work/collections-c-memory.out")"
echo "ASM: $(tr '\n' ' ' < "$work/collections-asm-memory.out")"
echo "Contabilidad de malloc/calloc/realloc/free y salidas del fixture balanceadas en ambos backends."
echo "::endgroup::"

echo "::group::Pruebas obligatorias de accesos fuera de límites"
expect_controlled_panic() {
  local source="$1" name="$2" expected="$3"
  local binary
  binary="$(compile_sanitized "$source" "$name")"
  set +e
  timeout 10s "$binary" >"$work/$name.out" 2>"$work/$name.err"
  local status=$?
  set -e
  if [[ "$status" -ne 101 ]] || ! grep -Fq "panic: $expected" "$work/$name.err"; then
    echo "::error::$source debe terminar con panic controlado (código 101, '$expected'); status=$status"
    cat "$work/$name.err"
    exit 1
  fi
  echo "Acceso inválido rechazado correctamente: $source"
}
expect_controlled_panic "tests/seguridad/runtime/lista_limites.lang" "list-read-oob" "indice fuera de rango"
expect_controlled_panic "tests/seguridad/runtime/lista_escritura_limites.lang" "list-write-oob" "indice fuera de rango"
expect_controlled_panic "tests/seguridad/runtime/mapa_limites.lang" "map-read-oob" "clave no encontrada"
expect_controlled_panic "tests/seguridad/runtime/option_none_unwrap.lang" "option-none-unwrap" "unwrap sobre None"
expect_controlled_panic "tests/seguridad/runtime/result_error_unwrap.lang" "result-error-unwrap" "unwrap sobre Err"
echo "::endgroup::"

echo "::group::Runtime C bajo ASan y UBSan"
cc -std=gnu11 -Wall -Wextra -Werror \
  -fsanitize=address,undefined -fno-omit-frame-pointer -g \
  tests/seguridad/runtime.c -o "$work/runtime-security"
"$work/runtime-security"
echo "Pruebas del runtime C superadas."
cc -std=gnu11 -Wall -Wextra -Werror \
  -fsanitize=address,undefined -fno-omit-frame-pointer -g \
  tests/seguridad/runtime_owned_string.c -o "$work/runtime-owned-string"
"$work/runtime-owned-string"
echo "Transferencia lg_owned_str/OwnerId correcta bajo ASan y UBSan."
echo "::endgroup::"

echo "::group::Frontera FFI C: ABI, movimientos y destructores externos"
ffi_source="tests/seguridad/ffi/main.lang"
ffi_generated="$work/ffi-main.c"
ffi_binary="$work/ffi-main"
if ! "$compiler" --emit-ffi-header "$ffi_source" > "$work/ffi.h"; then
  echo "::error::No se pudo emitir la cabecera ABI para el adaptador nativo"
  exit 1
fi
if ! "$compiler" --emit-c "$ffi_source" > "$ffi_generated"; then
  echo "::error::El fixture FFI debe pasar tipos, ownership y codegen"
  exit 1
fi
cc -std=gnu11 -Wall -Wextra -Werror \
  -fsanitize=address,undefined -fno-omit-frame-pointer -g \
  -I "$work" "$ffi_generated" tests/seguridad/ffi/adapter.c -o "$ffi_binary"
timeout 30s "$ffi_binary" > "$work/ffi-main.out"
if ! diff -u tests/seguridad/ffi/expected "$work/ffi-main.out"; then
  echo "::error::Salida incorrecta o transferencia/liberación FFI no conforme"
  exit 1
fi
echo "ABI FFI correcto: read/mut/own, movimientos y destructores externos verificados."
echo "::endgroup::"

echo "::group::Todos los ejemplos Vega bajo ASan y UBSan"
for source in ejemplos/*.lang; do
  [[ -f "$source" ]] || {
    echo "::error::No se encontraron ejemplos Vega"
    exit 1
  }
  name="$(basename "$source" .lang)"
  if [[ "$name" == "api" ]]; then
    # API declara contratos extern; async/callback aún no tienen codegen C.
    if ! "$compiler" "$source"; then
      echo "::error::El ejemplo API debe pasar tipos y ownership con contratos verificables"
      exit 1
    fi
    echo "Contratos externos verificados (frontend): $source"
    continue
  fi

  generated="$work/example-$name.c"
  binary="$work/example-$name"
  if ! "$compiler" --emit-c "$source" > "$generated"; then
    echo "::error::No se pudo generar C para el ejemplo: $source"
    exit 1
  fi
  cc -std=gnu11 -fsanitize=address,undefined \
    -fno-omit-frame-pointer -g "$generated" -o "$binary"
  case "$name" in
    archivos|genericos|hola|listas|mapas|memoria)
      timeout 30s "$binary"
      ;;
    servidor)
      # El servidor se prueba de extremo a extremo en codegen::tests con TCP.
      ;;
    *)
      echo "::error::Nuevo ejemplo '$name': clasifícalo explícitamente en run-security.sh"
      exit 1
      ;;
  esac
  echo "C instrumentado correcto: $source"
done
echo "::endgroup::"

echo "::group::Concurrencia C bajo ThreadSanitizer (preparación para hilos Vega)"
cc -std=c11 -Wall -Wextra -Werror -fsanitize=thread -fno-omit-frame-pointer -g \
  -pthread tests/seguridad/concurrencia/tsan.c -o "$work/tsan-runtime"
timeout 30s "$work/tsan-runtime"

cc -std=c11 -Wall -Wextra -Werror -fsanitize=thread -fno-omit-frame-pointer -g \
  -pthread tests/seguridad/concurrencia/tsan_race.c -o "$work/tsan-race"
set +e
TSAN_OPTIONS="halt_on_error=1:exitcode=66" timeout 30s "$work/tsan-race" >"$work/tsan-race.out" 2>"$work/tsan-race.err"
race_status=$?
set -e
if [[ "$race_status" -ne 66 ]] || ! grep -q "ThreadSanitizer: data race" "$work/tsan-race.err"; then
  echo "::error::ThreadSanitizer no detectó la carrera intencional; status=$race_status"
  cat "$work/tsan-race.err"
  exit 1
fi
echo "TSan detectó correctamente la carrera intencional."
echo "::endgroup::"

echo "Suite de seguridad completada."
