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
