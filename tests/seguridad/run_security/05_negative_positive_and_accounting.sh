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
