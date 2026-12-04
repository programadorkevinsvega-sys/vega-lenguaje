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
  "$compiler" --emit-c "$source" > "$generated"
  cc -std=gnu11 -Wall -Wextra -Werror \
    -fsanitize=address,undefined -fno-omit-frame-pointer -g \
    "$generated" -o "$binary"
  printf '%s\n' "$binary"
}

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
  timeout 30s "$binary"
  echo "Positivo ASan/UBSan correcto: $source"
  positive_count=$((positive_count + 1))
done
[[ "$positive_count" -ge 4 ]] || {
  echo "::error::Cobertura positiva incompleta"
  exit 1
}
echo "::endgroup::"

echo "::group::Prueba obligatoria de acceso fuera de límites"
oob_source="tests/seguridad/runtime/lista_limites.lang"
oob_binary="$(compile_sanitized "$oob_source" "out-of-bounds")"
set +e
timeout 10s "$oob_binary" >"$work/oob.out" 2>"$work/oob.err"
oob_status=$?
set -e
if [[ "$oob_status" -ne 101 ]] || ! grep -q "panic: índice fuera de rango" "$work/oob.err"; then
  echo "::error::El acceso fuera de límites debe terminar con panic controlado (código 101); status=$oob_status"
  cat "$work/oob.err"
  exit 1
fi
echo "Índice inválido rechazado con panic controlado."
echo "::endgroup::"

echo "::group::Runtime C bajo ASan y UBSan"
cc -std=gnu11 -Wall -Wextra -Werror \
  -fsanitize=address,undefined -fno-omit-frame-pointer -g \
  tests/seguridad/runtime.c -o "$work/runtime-security"
"$work/runtime-security"
echo "Pruebas del runtime C superadas."
echo "::endgroup::"

echo "::group::Todos los ejemplos Vega bajo ASan y UBSan"
for source in ejemplos/*.lang; do
  [[ -f "$source" ]] || {
    echo "::error::No se encontraron ejemplos Vega"
    exit 1
  }
  name="$(basename "$source" .lang)"
  generated="$work/example-$name.c"
  binary="$work/example-$name"
  "$compiler" --emit-c "$source" > "$generated"
  cc -std=gnu11 -fsanitize=address,undefined \
    -fno-omit-frame-pointer -g "$generated" -o "$binary"
  case "$name" in
    archivos|genericos|hola|listas|mapas|memoria)
      timeout 30s "$binary"
      ;;
    api|servidor)
      # Se compilan e instrumentan; requieren servicios o ejecución persistente.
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
echo "::endgroup::"

echo "Suite de seguridad completada."
