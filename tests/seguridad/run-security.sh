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

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
source "$script_dir/run_security/01_oracles_and_resource_accounting.sh"
source "$script_dir/run_security/02_string_struct_from_result.sh"
source "$script_dir/run_security/03_collections_and_audit.sh"
source "$script_dir/run_security/04_differential_fuzz.sh"
source "$script_dir/run_security/05_negative_positive_and_accounting.sh"
source "$script_dir/run_security/06_memory_limits_and_runtime.sh"
source "$script_dir/run_security/07_oob_runtime_and_ffi.sh"
source "$script_dir/run_security/08_examples_and_tsan.sh"
