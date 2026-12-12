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
    return status ? status : (live == 0 && lg_test_allocations == 1 && lg_test_frees == 1 ? 0 : 92);
}
EOF
cc -std=gnu11 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-omit-frame-pointer -g "$string_wrapper" -o "$string_binary"
timeout 30s "$string_binary" > "$work/resource-ssa-string.out"
if ! grep -Fxq "MEMORY_ALLOCATIONS=1" "$work/resource-ssa-string.out" \\
  || ! grep -Fxq "MEMORY_FREES=1" "$work/resource-ssa-string.out" \\
  || ! grep -Fxq "MEMORY_LIVE=0" "$work/resource-ssa-string.out"; then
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
