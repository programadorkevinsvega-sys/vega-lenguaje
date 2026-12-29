# Proposed OOP compiler architecture for Vega

> **Status: future architecture proposal.** This document does not modify the
> current compiler architecture or claim implementation. OOP work is blocked
> by the entry gates in [ROADMAP_OOP.md](ROADMAP_OOP.md). For current
> architecture and limits, see [ARQUITECTURA_COMPILADOR.md](ARQUITECTURA_COMPILADOR.md),
> [ARCHITECTURE.md](ARCHITECTURE.md), and [IR_VEGA_V0.md](IR_VEGA_V0.md).

## 1. Architectural constraints

The future OOP extension must use one Vega language semantics, one common
frontend, and the canonical verified representations. It must not add:

- A Java-specific frontend or a second type/ownership checker.
- A class-only compiler pipeline or separate class ABI.
- Backend-specific acceptance rules that change Vega program meaning.
- A hidden C generation step for ASM.
- Runtime assumptions based on raw pointers, implicit `Box`, garbage
  collection, or uncontrolled shared references.

The mission covers the capability families listed in
[OOP_VEGA.md](OOP_VEGA.md#24-mission-scope-commitment). Local/anonymous types
and complete error-handling/recovery semantics may be scheduled after the
initial subset, but cannot be omitted from the final architecture. OOP-0 may
choose Vega-native equivalents instead of Java constructs only after it
records their capability mapping and acceptance criteria.

The intended pipeline is:

```text
Vega source
  -> lexer/parser and AST
  -> name and visibility resolution
  -> type checking and method/trait resolution
  -> ownership, borrow, lifetime and initialization checking
  -> typed frontend model
  -> Verified IR
  -> Resource SSA / verified low-level representations
  -> verified layout and Drop plans
  -> independent target-specific C / ASM lowering
  -> runtime and executable
```

This is a future integration contract, not a description of today's OOP
support. The present C and ASM pipelines have distinct scalar/Resource
subsets; this document does not claim that they already consume one complete
common low-level IR.

## 2. Semantic model boundaries

### 2.1 Frontend ownership of meaning

The frontend must resolve:

- Whether a declaration is a struct, class, trait/interface, or enum.
- Generic arguments and specialized nominal identities.
- Visibility at the declaration/use site.
- The exact base class and implemented behavioral contracts.
- Whether a method call is statically resolved or dynamically dispatched.
- The selected overload and validated override relationship.
- The receiver and argument modes (`read`, `mut`, `own`).
- Constructor initialization order and initialized-field state.
- Valid upcasts, checked downcasts, and lifetime-preserving dynamic views.

Backends receive resolved semantic decisions. They must not infer that a
method is virtual from its name, infer class ancestry from field prefixes, or
guess access permissions from generated symbols.

### 2.2 Proposed semantic identities

The following are abstract concepts for design; they are not current Vega
types, Rust structures, or approved IR instruction names:

- `ClassTypeId`: nominal identity of a class declaration.
- `SpecializedClassTypeId`: the class plus concrete generic arguments.
- `BaseProjection`: a verified relationship from a derived object to one
  declared base subobject.
- `MethodId`: a resolved method declaration, separate from its source name.
- `DispatchTarget`: a statically resolved body or verified dynamic slot.
- `InterfaceView`: a typed data view plus the identity of its behavioral
  contract.
- `ObjectIdentity`: optional identity needed by an approved identity
  operation; not interchangeable with an address or `OwnerId`.
- `ClassLayout`: target-profiled layout for a concrete specialized class and
  its base subobjects.
- `ClassDropPlan`: destruction order and field state for one concrete layout.

These concepts must be reconciled with `TypeFacts`, `OwnershipFacts`,
`ResourceSsaModule`, `ResourceLowLevelModule`, `OwnerId`, `ValueId`, allocation
identity, layouts, and Drop plans before implementation. They must not form a
parallel ownership model. In particular, owner identity tracks the current
owner of a value; object identity, if made observable, tracks the language
object across valid moves. Whether those can share an existing canonical
identity is an approval decision.

## 3. Compiler pipeline integration

| Stage | Required OOP responsibility | Current status |
|---|---|---|
| Lexer/parser | Eventually parse approved class, visibility, constructor, inheritance, override, interface, checked type-test/pattern, and attribute syntax. | **NOT SUPPORTED** for class OOP. Existing `struct`, `enum`, `trait`, `impl`, method, generic, and receiver syntax is parsed. |
| AST/name resolution | Represent declarations and resolve names, imports, inherited members, visibility, overload sets, lexical local/anonymous type scope, validated metadata, and ambiguity deterministically. | Existing AST models structs/enums/traits/impls; no class/inheritance graph. |
| Type checking | Check base/interface contracts, constructors, access, object-safety, overrides/attributes, method modes, static/dynamic calls, generic constraints, type-pattern refinement, and approved equality/hash/clone contracts. | Existing checker handles only current v0 type/trait/method capabilities. |
| Ownership and initialization | Check moves, borrows, `self`, partial initialization, constructor escape, subobjects, explicit captures, error propagation/recovery, and destruction paths. Any selected handler or cleanup construct must be modeled in the same control-flow/Drop semantics. | Existing ownership model is not a class lifecycle verifier. |
| Typed frontend model | Preserve resolved class IDs, selected methods, receiver modes, base/interface relations, visibility decisions, layouts' source facts, and initialization states. | Existing frontend model has no OOP class model. |
| Verified IR | Independently validate class declarations, hierarchy constraints, dispatch targets, constructors, conversions, and effects. | Current Verified IR has no class instructions or inheritance contract. |
| Resource SSA | Preserve owner/object identity relationships, projections, field initialization, dynamic views, calls, and Drop across paths. | Existing Resource SSA supports documented non-OOP subsets only. |
| Layout and Drop | Specialize concrete class layouts per target and derive recursively verified base/field destruction plans. | Existing layout/Drop support is bounded to documented types and target profiles. |
| C backend | Lower the verified class/dispatch semantics to native C structures and calls, with explicit runtime support where needed. | No complete class backend. Existing resource subsets remain independent. |
| ASM backend | Lower the same verified semantics natively for each declared target/ABI; reject missing lowerings without C fallback. | No complete class backend. Existing ASM support remains subset-specific. |
| Native backend | When available, consume the same verified semantic contract or a verified refinement. | No OOP support or parity claim. |
| Tests/certification | Exercise every OOP mission-scope capability or its approved Vega-native equivalent at each applicable layer, including local/anonymous types, error recovery/cleanup, type refinement, metadata, interface conflicts, and common-object contracts; report evidence by target/subset. | OOP-specific suite and certification do not exist. |

## 4. Type-system extensions to design

Before adding syntax, settle these type-system questions:

1. Whether class declarations are a new nominal kind or a constrained
   extension of existing structs/impls.
2. How `Self`, class type parameters, inherited generic parameters, and
   constructor return types are represented.
3. Whether a class can implement existing traits directly, and which traits
   are eligible as dynamic interfaces.
4. How method lookup searches the class, base chain, traits, default methods,
   and imports, and when an explicit qualification is required.
5. How overload resolution works with generic bounds, receiver modes, and
   explicit conversions.
6. Which class types are sized, and how an unsized dynamic view is carried.
7. Whether a class subtype is accepted where a base/interface type is
   expected, and how the conversion preserves borrowing and ownership.
8. Whether generic variance is forbidden initially or proven and declared.
9. How class equality, identity, hashing, and `Copy`/`Clone` relate.
10. Which auto traits or compiler-generated implementations are allowed, and
    how each derives only from verified field/base properties.
11. Which Vega-native mechanism provides the complete OOP error-handling
    capability: propagation, local recovery/handler selection, composition,
    and guaranteed cleanup. Define interaction with panic, unwinding, FFI,
    and Drop. `Result`/`?` is a candidate, not an automatic equivalence proof
    for every `throw`/`catch`/`finally` use case.
12. Which representation provides local and anonymous type capabilities:
    local nominal declarations, anonymous contract implementations, or a
    demonstrated composition of local types/closures/traits. Define lexical
    identity, scope, generic environment, and explicit capture/lifetime rules;
    these capabilities remain in mission scope even if implemented later.
13. Whether runtime type identification is available only through checked
    patterns/refinement or also a predicate; define its relationship to
    `match`, `Option`, and borrowed/owned views.
14. Which built-in attributes exist, whether they are compile-time-only,
    how unknown/deprecated metadata behaves, and whether user metadata can
    ever be reflected at runtime.
15. Whether interfaces can extend other interfaces, and how inherited
    constants, generic contracts, and unrelated default-method conflicts are
    resolved.
16. Whether common object operations are explicit traits/free functions or
    inherited methods; define equality/hash consistency, formatting effects,
    cloning depth/failure, and clone identity.

No variance, object-safety, subtype conversion, or overload rule may be
inferred from Java or another language. Existing `TypeRef` and type facts must
be extended only after the canonical model is approved.

## 5. Layout, inheritance, and ABI

### 5.1 Layout contract

Every concrete specialized class needs a complete target-specific layout:
size, alignment, padding, field offsets, base-subobject offsets, any dispatch
metadata, and recursive Drop order. Layout must be verified before an emitter
uses it. Unspecialized generic class layouts are templates, not physical ABI
facts.

A base-at-offset-zero representation is one possible initial strategy because
it simplifies single inheritance, but it is not approved by this document.
Any alternative must define safe pointer/view adjustment without exposing
private runtime layout. Layout recursion by value and unsized class fields
must be rejected unless their size is demonstrable.

### 5.2 ABI contract

The OOP semantic model is independent of the C, ASM, and future native ABI.
Internal target-specific lowering may use C structs, explicit descriptor
tables, or native data layouts, but must preserve the same verified behavior.
No ABI stability promise is implied. Exporting a class through FFI requires a
separate versioned representation, toolchain/profile fingerprint, ownership
contract, and real integration tests under the existing FFI rules.

### 5.3 Dynamic metadata

If vtables or descriptors are selected, the verified model must bind each
dispatch slot to:

- A contract/type identity and concrete specialized implementation.
- The full method signature, generic constraints, and receiver mode.
- A validated target-specific function entry.
- The object's actual dynamic type and valid base/interface views.
- A Drop operation compatible with the object owner and allocator.
- Any validated compile-time declaration metadata and its provenance.

An emitter may not accept a table based only on matching slot counts or
method names. Type metadata cannot be user-forged or mutated into an
incompatible layout.

## 6. Dispatch design

### 6.1 Static dispatch

Generic trait calls continue to resolve at compile time. Monomorphization must
specialize method bodies, generic base relations, layouts, and Drop plans
consistently. Static dispatch cannot acquire runtime sharing or allocation
implicitly.

### 6.2 Dynamic dispatch

The IR should express a typed dynamic call with a verified contract and
receiver mode, not a raw function pointer. Candidate representations include:

- A vtable reference plus data address.
- A compiler-generated dictionary/descriptor.
- A tagged representation with explicit match dispatch.

The design must compare code size, call cost, target portability, ABI
stability, and object-safety limits. Whichever representation is selected,
the semantic operation is common; C and ASM may lower it differently but
cannot change receiver permissions, return ownership, errors, or Drop.

### 6.3 Devirtualization

Devirtualization is an optimization, not a language semantic. It is allowed
only when class finality, sealed hierarchy, concrete type, or other verified
facts prove the target. Tests must compare optimized and unoptimized
behavior; unverified whole-program assumptions are forbidden.

## 7. Construction, initialization, and destruction

The typed frontend and verified IR must distinguish:

- Storage allocated/reserved but not initialized.
- Each initialized base subobject and field.
- A fully initialized instance eligible to escape or dispatch.
- A construction failure and the subset of fields that must be dropped.
- An owned value moved to a new location without changing its logical
  identity, if identity is approved.
- Destruction of the most-derived object and all live base/field subobjects.

Constructor chaining is explicit in the IR. An object cannot be passed to
user code, published to shared storage, or virtually dispatched before the
construction invariant is complete. A failed constructor cleans exactly the
initialized subobjects in the approved order.

Drop remains deterministic and uses the canonical owner/Drop model. A class
does not get Java-style finalizers. If the language supports user-defined
destruction hooks, their effect restrictions and panic/unwind behavior must
be explicit. `Future[T]` cancellation and async destruction remain blocked
until the existing async state-machine contract supports them.

### 7.1 Error and exception paths

The initial design candidate uses explicit `Result`/`?` edges for recoverable
errors. Whether that model, combined with `match` and verified scope cleanup,
covers the full OOP error-handling capability is an OOP-0 decision; do not
exclude recovery/handler use cases merely because traditional Java keywords
are absent. A Vega-native handler or cleanup construct is required if the
candidate leaves a documented capability gap. Panic/unwind is separate from
recoverable typed errors and is not an implicit conversion to a caught error.

Every propagation, recovery, or constructor-failure edge must carry
initialized-field state into verified cleanup and execute Drop exactly once.
Any explicit handler/error-recovery construct must define selection,
effects, unwind boundaries, rethrow behavior where applicable,
destructor-failure behavior, FFI interaction, and verified cleanup for every
exit. No handler or cleanup form may bypass the canonical ownership and Drop
contract.

## 8. Verified IR and Resource SSA obligations

OOP operations must be represented before code generation. Proposed semantic
operations (names are illustrative, not approved instruction names) include:

- Class/type declaration and specialization metadata.
- Verified base and interface implementation relations.
- Access-control validation evidence for separately compiled interfaces.
- Constructor call and per-field/base initialization transitions.
- Statically resolved method calls and typed dynamic dispatch.
- Base/interface view conversion with lifetime and ownership mode.
- Checked type test/downcast with explicit success/failure result.
- Type-refining pattern branches, preserving the original owner/borrow mode.
- Class field projections and inherited field ownership.
- Class Drop plan reference and partial-construction cleanup.
- Validated compile-time attributes/metadata, without runtime authority unless
  separately approved.
- Resolved equality, hashing, formatting, and clone operations with explicit
  effects and ownership contracts.

The independent verifier must reject malformed hierarchy cycles, duplicate
or ambiguous method IDs, inaccessible declarations, invalid overrides,
incompatible generic substitutions, dispatch-table mismatches, invalid
base/interface casts, impossible field states, invalid Drop order, invalid
type-test refinements, and ownership/lifetime escapes. Error propagation and
any future exception edges must preserve cleanup exactly once. Metadata cannot
grant unchecked access or trust. It must not rely on the frontend AST after
the representation boundary.

Resource SSA must preserve `OwnerId` and allocation identity through
construction, moves, method calls, base projections, interface borrows, and
destruction. If `ObjectIdentity` is introduced, its relationship to
`OwnerId`, allocation IDs, and aliases must be defined and verified rather
than independently regenerated by a backend.

Low-level lowering may change representation only through a verified
transformation or an explicitly checked refinement relation. A backend must
reject an unsupported OOP operation before emitting a usable artifact. It
cannot drop ownership effects, synthesize a generic pointer, omit a
destructor, or fall back from ASM to C.

## 9. Backend and runtime contracts

### C

The C backend may use native structures and generated dispatch metadata only
after a target-specific layout and Drop plan are verified. It must preserve
access decisions, moves, borrows, identity when observable, error paths, and
exactly-once destruction. C compilation success is not a proof of semantic
correctness.

### ASM

ASM needs a native lowering for the same verified class operation and target
ABI. It must preserve registers, stack alignment, calling conventions,
subobject offsets, dynamic receiver modes, and cleanup paths. If no verified
lowering exists, the selected ASM backend rejects the program. It must not
translate to C or rely on C-generated symbols.

### Runtime and allocation

Runtime support must state allocator/deallocator pairing, allocation failure,
descriptor validity, dynamic call behavior, shared handles if approved, and
Drop execution. Ordinary programs without dynamic OOP should pay no OOP
runtime cost. Hidden global registries, implicit heap boxing, and unbounded
reflection are not acceptable substitutes for a defined object model.

## 10. Formal verification integration

The formal roadmap must receive explicit obligations for class and base
layout preservation, constructor initialization/failure cleanup, access
control, method/interface dispatch, override compatibility, substitutability,
checked casts/type-test refinement, ownership and Drop ordering, error
propagation, selected recovery/handler semantics and cleanup, object identity
and common operations, interface inheritance/default resolution, metadata
validation, local/anonymous capture safety or its approved equivalent, generic
specialization, each IR transformation, and backend equivalence.

Tests, fuzzing, sanitizers, differential execution, or a successful compiler
build provide empirical evidence. They do not prove these mathematical
properties. Formal states remain `pending` until theorem statements,
assumptions, connected artifacts, and kernel-checked proofs are recorded in
the VFV system.

## 11. Architectural exit criteria

The architecture is ready to claim a specific OOP feature only when:

1. Its source semantics and syntax have explicit approval.
2. The common type and ownership contracts are specified.
3. Its frontend facts are preserved in a typed, self-contained representation.
4. Independent verification checks the OOP invariants.
5. Layout, Drop, and runtime behavior are defined for each concrete target.
6. C and ASM have independent real lowerings for the claimed subset.
7. Positive, negative, memory, and differential tests pass without reducing
   prior coverage.
8. Documentation reports the exact stage and subset rather than saying
   "OOP supported" globally.
9. Formal obligations are tracked separately and no test is misrepresented as
   a theorem.

See [OOP_VEGA.md](OOP_VEGA.md) for semantic proposals and the decision
register, [ROADMAP_OOP.md](ROADMAP_OOP.md) for sequencing, and
[ROADMAP_VERIFICACION_FORMAL.md](ROADMAP_VERIFICACION_FORMAL.md) for proof
obligations.
