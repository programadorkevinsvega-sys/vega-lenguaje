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

echo "::group::Pruebas negativas del verificador"
negative_count=0
for source in tests/seguridad/negativos/*.lang; do
  [[ -f "$source" ]] || {
    echo "::error::No hay fixtures negativos en tests/seguridad/negativos/"
    exit 1
  }
  if "$compiler" "$source" >"$work/negative.out" 2>"$work/negative.err"; then
    echo "::error::$source debía ser rechazado por Vega, pero fue aceptado"
    cat "$work/negative.out"
    exit 1
  fi
  echo "Rechazado correctamente: $source"
  negative_count=$((negative_count + 1))
done
[[ "$negative_count" -gt 0 ]] || {
  echo "::error::No se ejecutó ningún caso negativo"
  exit 1
}
echo "::endgroup::"

echo "::group::Runtime C bajo ASan y UBSan"
cc -std=gnu11 -Wall -Wextra -Werror \
  -fsanitize=address,undefined -fno-omit-frame-pointer -g \
  tests/seguridad/runtime.c -o "$work/runtime-security"
"$work/runtime-security"
echo "Pruebas del runtime C superadas."
echo "::endgroup::"

echo "::group::Código C generado bajo ASan y UBSan"
for source in ejemplos/*.lang; do
  [[ -f "$source" ]] || {
    echo "::error::No se encontraron ejemplos Vega"
    exit 1
  }
  name="$(basename "$source" .lang)"
  generated="$work/$name.c"
  binary="$work/$name"

  "$compiler" --emit-c "$source" > "$generated"
  cc -std=gnu11 -fsanitize=address,undefined \
    -fno-omit-frame-pointer -g "$generated" -o "$binary"

  case "$name" in
    archivos|genericos|hola|listas|mapas|memoria)
      timeout 20s "$binary"
      ;;
    api|servidor)
      # Servicios de larga duración: se verifica el C y su instrumentación,
      # pero no se inicia un servidor dentro de CI.
      ;;
    *)
      echo "::error::Nuevo ejemplo '$name': define explícitamente si es finito o servidor en run-security.sh"
      exit 1
      ;;
  esac
  echo "C instrumentado correcto: $source"
done
echo "::endgroup::"
