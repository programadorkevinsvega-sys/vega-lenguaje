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
