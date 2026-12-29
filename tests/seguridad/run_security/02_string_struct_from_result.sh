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
