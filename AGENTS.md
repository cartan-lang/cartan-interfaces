# Working in cartan-interfaces

Read README and the crate header in `src/lib.rs` first. The shared rules are
in Cartan's [AGENTS.md](../cartan/AGENTS.md); this file adds only what is
specific to this repository.

## Scope

- The contracts are aspirational: they state what should cross each boundary,
  designed from requirements. Component source is brought into compliance
  with them; they are never bent to fit existing code, and existing code and
  older ABI records are no authority for a contract. The
  [interface contracts record](../cartan/docs/records/interface-contracts.md)
  governs.
- The crate holds plain types and trait signatures. Its only logic checks
  that a description is well formed and, at the device boundary, numbers a
  unit's entries and chooses the one each launch takes. It has no
  dependencies.
- `src/lib.rs` holds every type and trait with its documentation, in reading
  order, and no `impl`. Every `impl`, including the checks, is in
  `src/checks.rs`. Tests are in `src/tests.rs` and cover only that logic
  and the device trait's signatures and forwarding.
- State only what crosses a boundary: between a compiler and a runtime,
  between an application and a runtime, between a runtime and a device, and
  between a session and its execution engine. Define each term once, as a
  type where it can be one, in that type's documentation.
- A contract must let shared structure be stated once and referred to. Never
  add a form that has to write a shared thing out at each use, or that rules
  out hash-consing or hoisting on either side. Check each addition against
  nested Structs with Array members and against an expression used in both
  branches of a conditional.
- A change here is an agreement between the components on both sides of a
  boundary. Check it against both before committing. A request for a
  revision goes to the owner with the requirement, what the contract cannot
  express and the smallest change.
- Keep the crate publishable on its own: state rationale directly, and do not
  refer to mechanisms inside other components, to workspace records or to
  people.
- Mark a part not yet written with a doc paragraph starting `Gap:`, which is
  intentional and not a task, and an open choice with `Decide:`, so that
  `grep` lists every open point.

## Checks

Run before every commit. There is no `docs/` here to check.

```sh
cargo fmt --check
cargo test --locked
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
```
