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
