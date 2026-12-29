# Roadmap: Optional Full Object-Oriented Programming

> **Status: planned future phase; implementation has not started.** This
> roadmap is documentation, not authorization to change the compiler. OOP
> remains optional. No class, inheritance, interface-dispatch, or related
> language feature may be implemented during the current architecture/P0 work.

The semantic proposal is in [OOP_VEGA.md](OOP_VEGA.md), and the compiler
integration design is in [OOP_ARCHITECTURE.md](OOP_ARCHITECTURE.md). Neither
supersedes normative v0 or reports OOP as available.

## 1. Phase identity and sequencing

The dedicated phase is named **Optional Full Object-Oriented Programming —
OOP Phase**. Its milestones use the OOP-0 through OOP-5 identifiers below;
they do not rename, replace, or reorder existing VFV (`VF1`–`VF8`), DX/AX, P0,
or architecture-refactoring history.

The current task is documentation-only. It does not start OOP-0 or satisfy any
implementation entry condition. The OOP phase may start only after all of the
following are verified on the same relevant branch/commit or recorded
readiness review:

1. Architectural modularization for PR #13 is complete, with its review and
   required integration evidence.
2. The permanent 300-logical-line source gate reports zero violations.
3. All original tests, fixtures, assertions, security checks, and supported
   behavior remain preserved; no gate has been weakened to obtain a pass.
4. Required architectural checks and the repository's complete quality
   workflow pass.
5. P0 technical gates are closed with observable evidence on the commit,
   including backend subsets and security acceptance as required by the
   current P0 definition.
6. The OOP proposal and architecture are available for review. Approval of
   blocking design decisions and normative updates are OOP-0 exit conditions,
   not prerequisites for starting that design milestone.

Do not infer readiness from a historical CI run, a passing source-line test
alone, these documents, or a feature that parses. Consult the current commit
and CI. If any entry condition is absent, OOP implementation remains blocked.

OOP-0 es un milestone de diseño y puede realizarse en paralelo con VF1 después
del cierre de P0, una vez satisfechas las demás condiciones de entrada de OOP.
No autoriza cambios de producción ni cambios silenciosos al baseline que VF1
formaliza. **OOP-1 no puede comenzar antes de que VF1 cierre su baseline y
OOP-0 haya salido**; al iniciar, se vuelven a verificar las puertas de entrada
en la revisión concreta. No es necesario esperar VF2–VF8 completos, pero las
garantías formales OOP permanecen pendientes hasta sus fases VF aplicables.
La regla transversal está en
[ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md).

## 2. Milestones

| Milestone | Scope and dependencies | Required evidence | Exit condition |
|---|---|---|---|
| **OOP-0 — Final design baseline** | Starts after the phase-entry gates; unresolved OOP decisions are inputs to this design milestone, not entry requirements. Reconcile the decision register and freeze class/struct distinction, constructors, access, inheritance, interface/trait composition, equality/identity/hash/format/clone contracts, complete error-handling/recovery/cleanup capability, runtime type tests and patterns, annotations/metadata, local/anonymous type capabilities, nullability, Drop, syntax, layouts, and initial supported subset. | Approved syntax and semantics; updated normative specification if v0 changes; architecture/IR contract reviewed; ownership, performance, ABI, security, and formal impacts recorded. For every mission capability, record its Vega design or equivalent, implementation milestone, compatibility behavior, and positive/negative acceptance cases. | The approved design is internally consistent and every mission capability is mapped; no family may be excluded without explicit user-approved scope change. Any unresolved decision blocks OOP-0. No implementation is counted toward OOP-0. |
| **OOP-1 — Core classes and objects** | Depends on OOP-0 and VF1 baseline closure. Implement nominal class declarations, fields, methods, constructors, explicit access modifiers, `self`, initialization states, and deterministic Drop for a bounded subset. Keep free functions and non-OOP programs unchanged. | Parser/AST, resolution, type-check, ownership and initialization positives/negatives; typed/verified IR; layout and Drop tests; real C execution; ASM execution only for a separately verified subset. | Constructed objects are never partially observable; moves, borrows, failures, and destruction preserve the approved model; unsupported combinations reject before emission. |
| **OOP-2 — Inheritance and abstraction** | Depends on OOP-1 and verified class layouts/Drop. Add approved single inheritance, base/derived conversions, abstract classes/methods, constructor chaining, `super`, overriding, and final restrictions. | Hierarchy/visibility and override negatives; base layout and initialization tests; exactly-once destruction across inheritance; differential tests for the shared C/ASM subset. | Only valid, complete concrete classes instantiate; base views preserve type, ownership, lifetime, and layout; every unsupported hierarchy is rejected. |
| **OOP-3 — Interfaces and polymorphism** | Depends on OOP-2 and an approved traits/interfaces design. Add multiple interface/trait implementations, approved interface-inheritance behavior, object-safety rules, inherited constants/default-method resolution, type-refining match patterns, static/dynamic dispatch, and verified dispatch metadata. | Dispatch target/signature tests, missing/ambiguous method and constant negatives, cyclic interface graph rejection if inheritance is enabled, type-test refinement and failed-match tests, interface lifetime/ownership tests, both backend lowerings for declared subsets, and differential execution. | Every dynamic call targets a verifier-approved implementation and preserves receiver permissions; inherited members resolve deterministically; no raw or guessed function-pointer dispatch is accepted. |
| **OOP-4 — Advanced and deferred capability families** | Depends on OOP-3. Implement all mission-scope capabilities not delivered earlier, including local/anonymous type behavior and the complete approved error-handling/recovery/cleanup design. Also add the approved overload, static/final/sealed, checked RTTI/downcast, attribute/metadata, common object-operation, and generic class/interface subsets. A Vega-native equivalent is acceptable only if it meets the OOP-0 capability mapping. | Per-family parser/type/ownership/IR/backend tests; attribute validation and metadata negatives; local/anonymous capture and lifetime tests; error recovery/cleanup and Drop tests; cast/descriptor mutation negatives; equality/hash, formatting, and clone contracts; measured performance for added runtime costs. | Every mapped capability has the approved implementation or demonstrated Vega equivalent across its declared target/backend matrix. A family cannot be deferred past this milestone or silently dropped. |
| **OOP-5 — Full integration and certification** | Depends on OOP-1 through OOP-4 for every capability mapped in OOP-0, common verified representations, and relevant VFV milestones. Integrate typed IR, Verified IR, Resource SSA, generic specialization, Drop, C, ASM, future native backend when available, runtime, FFI boundaries, and formal obligations. | Preserved legacy suite; positive/negative tests for every scope-matrix row; sanitizer and resource-accounting runs where applicable; C/ASM differential corpus; real toolchain builds; versioned support matrix; VFV certificates for any formal claim. | All OOP mission capabilities are supported end-to-end or through their approved Vega-native equivalents for the promised target/subsets. OOP-5 cannot close with merely documented/frontend-recognized rows. Any scope reduction first requires user approval and simultaneous proposal/roadmap updates. No theorem is claimed without kernel-checked evidence. |

Milestones can be split into small PRs, but dependency order is mandatory.
Each PR must preserve the common semantic contract and pass the acceptance
gates for the feature it enables. A failing milestone blocks dependent work;
it does not authorize reducing prior tests.

## 3. Shared milestone acceptance rules

Every milestone must:

- Preserve all procedural, functional, generic, and systems programs that
  previously compiled, unless an independently approved breaking design says
  otherwise.
- Maintain one frontend and one type/ownership semantics across C and ASM.
- Represent constructor state, moves, receiver modes, dispatch, type identity,
  and Drop in the verified semantic model before backend emission.
- Reject unsupported features explicitly. Never fall back from ASM to C,
  fabricate a pointer representation, or bypass the Verified IR gate.
- Include positive and negative parser, type-check, ownership, IR,
  layout/Drop, backend, and runtime tests where applicable.
- Cover the complete approved error propagation, recovery/handler and
  cleanup semantics, including unwind paths where supported. Cover type-test refinement,
  metadata validation, interface default/constant conflicts, and object
  equality/hash/format/clone contracts before claiming those features.
- Compare C and ASM behavior for the exact shared subset, including output,
  exit code, errors, resource accounting, and destruction behavior.
- State target, ABI, and subset limits in docs and tests. Do not claim general
  parity from a single fixture.
- Record implementation status separately from specification and formal
  status. Tests and sanitizers are not mathematical proofs.

## 4. Relationship to existing work

P0 retains its current priority. This roadmap does not reorder architecture
refactoring, DX/AX, VFV, LSP/MCP, parallel/hardware work, or Verified
Bootstrap. The OOP proof obligations are tracked in
[ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md); that roadmap
retains its own P0 gate and phase identifiers.

The OOP phase does not make C++ FFI, `unsafe`, garbage collection, implicit
shared ownership, Java-compatible ABI, or unsupported native backends
available. Those require separate approved contracts and gates.

## 5. Status reporting

Until the entry conditions pass, report **PLANNED / BLOCKED — documentation
only**. After work begins, report each feature using the repository's scale:
specified, frontend-recognized, represented and verified in IR/Resource SSA,
implemented in backend/runtime with target/subset, and certified by observed
tests/CI. Do not use the unqualified statement "Vega supports OOP" until the
end-to-end scope is enumerated and its acceptance evidence is available.
