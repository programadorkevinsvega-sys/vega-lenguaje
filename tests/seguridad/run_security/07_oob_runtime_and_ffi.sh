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
