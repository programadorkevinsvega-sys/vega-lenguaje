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
