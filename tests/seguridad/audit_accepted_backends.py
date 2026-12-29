#!/usr/bin/env python3
"""Facade de auditoría diferencial de programas Vega aceptados."""

from audit_accepted_backends_fixtures import audit_accepted_fixtures
from audit_accepted_backends_scalar import run_scalar_differential


def main() -> None:
    import random
    import tempfile
    from pathlib import Path

    from audit_accepted_backends_context import SEED

    rng = random.Random(SEED)
    with tempfile.TemporaryDirectory(prefix="vega-backend-audit-") as temp:
        work = Path(temp)
        checked, scalar_cases = run_scalar_differential(rng, work)
        audit_accepted_fixtures(work)
        print(f"Casos escalares generados y ejecutados en ambos backends: "
              f"{scalar_cases} (32 aritméticos + 16 CFG); seed={SEED}")
        print(f"Ejecuciones/oráculos escalares verificados: {checked}; seed={SEED}")


if __name__ == "__main__":
    main()
