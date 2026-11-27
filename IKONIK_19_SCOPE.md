# IKONIK_19_SCOPE.md — Phase 173: the frozen 1.9 scope + the gate

The ratification + freeze document for **1.9 — Stateful Verified Smart Contracts
(`Record` → Solidity `struct` + `--state`)**, the second milestone on Morphic's
**Ikonik** rung. Source material: [`IKONIK_19_AUDIT.md`](IKONIK_19_AUDIT.md)
(Phase 172, measured against `v1.8.0` / `master` at `fb02782`; probe artifact
[`tests/phase172_stateful_solidity_probes.rs`](tests/phase172_stateful_solidity_probes.rs),
8 probes, every empirical claim carrying a `P172|` line or exact file/line
citation).

**Ratification.** On 2026-11-27 the owner delegated the 1.9 direction choice
(*"gas aku beri kamu untuk ambil keputusan ini"*) and ratified the audit's
recommended package **D1a–D9a** (*"gas"*), recorded here in the open so every
decision remains individually inspectable. Per D9a, this milestone is one
honesty story under one gate: pure state-transition Morphic specs over module
`Record` types compiled into verified Solidity `struct`s and stateful storage
contracts backed by standalone PCC bundles and real Shanghai EVM multi-tx +
atomic-rollback execution.

This document freezes:

- **the ratified decisions** (§1): D1a–D9a with their audit grounds.
- **the milestone's contents and non-scope** (§2): what 1.9 builds, lockstep
  version `1.9.0`, and explicit deferrals.
- **module `types` plumbing & PCC `Bundle` contract** (§3): Phase 173.
- **Record → Solidity `struct` & stateful `--state` contract layout** (§4):
  Phase 174.
- **the CLI surface & committed stateful exhibits** (§5): Phase 174.
- **the stateful proof-boundary NatSpec disclosure** (§6): extending D8a.
- **the stateful Node EVM harness** (§7): Phase 175.
- **the gate** (§8): five frozen clauses and the closing line verbatim.
- **the phase plan** (§9): Phases 173–176.

Phase 173 lands this freeze plus module `types` threading (`api`, `package`,
`main`) and additive `types` support in PCC bundles (`bundleVersion: 1`).
Phase 174 lands Record → Solidity `struct` emission, `--state <TypeName>`
stateful contract assembly, and the committed `SimpleVault` and `Escrow`
exhibits. Phase 175 extends `tests/solidity_evm_runner.cjs` and verifies real
Shanghai EVM constructor reverts, storage persistence, `view` queries, and
atomic rollback. Phase 176 runs the 5-clause 1.9 gate, updates CI, merges, and
stamps `v1.9.0` in lockstep.

---

## 1. The ratified decisions (D1a–D9a)

**D1a — Stateful contract model & language surface: pure state-transition specs
over a module `Record` type — ZERO new Morphic syntax.**
*Grounds:* Multi-spec `.morph` modules already parse, typecheck, evaluate, and
Z3-verify `type <State> = { ... }` Records (`P172|parse-typeck-eval`,
`P172|exhibit` 11/11 Tier-1 `Verified`). Lowering `init(...) -> S` to
`constructor`, transitions `f(s: S, ...args) -> S` to `public` mutators over
`S private _state`, and queries `q(s: S, ...args) -> T` (`T != S`) to `public
view` while preserving every pure Morphic spec as `internal pure`
`_morphic_<name>` guarantees inductive invariant preservation and structural
absence of reentrancy with zero parser/grammar churn (`P172|evm-stateful`,
`solc@0.8.28` 0 warnings).

**D2a — Module `types` plumbing: preserve `checked.spec.types` through
`src/api.rs`, `src/codegen/package.rs` (`admit_user_specs`), and `src/main.rs`
(`morphic build`), constructing `SynthesisEngine::with_module_spec` and
`Verifier::with_module` throughout.**
*Grounds:* Measured in `P172|z3-types` (`with_module=Verified` vs
`without_types=Inconclusive`) and `P172|synth|case_f_current_api_drops_types`.
Zero behavior change when `types` is empty.

**D3a — PCC `Bundle` format (`src/pcc.rs`): keep `bundleVersion: 1` with an
additive optional field `#[serde(default, skip_serializing_if = "Vec::is_empty")]
pub types: Vec<TypeDef>` on `Bundle`, produced via `produce_bundle_with_types`
and re-verified inside `verify_bundle`.**
*Grounds:* All 35 shipped `packages/bundles/*.bundle.json` files (`267,156 B`,
`P172|standing`) and all 1.8 `DeFiMath` bundles stay byte-for-byte identical,
while Record/stateful contract bundles independently re-verify at Tier-1 under
`morphic verify-bundle` and refuse tampered `types` by name.

**D4a — Record → Solidity `struct` type, expression, and IR contract
(`src/codegen/solidity.rs`): map `TypeKind::Record` (direct-ABI scalar /
`String` / scalar `List<T>` fields and acyclic nested Records) to Solidity
`struct <Name> { ... }` (`SolValTy::Struct(String)`), supporting `FieldAccess`,
`RecordLit` (`Name({ f: v, ... })`), on-demand `_morphic_eq_<Struct>` for
record `Eq`/`Neq`, and `SpecExpr::Field` / `SpecExpr::RecordLit` in
`require(...)`; hard-refuse undeclared `Named`, cyclic structs, `List<Record>`,
and unsupported field types (`Float`, `Char`, `Option`, `Result`, `Map`, `Set`,
`Function`) by name.**
*Grounds:* Confirmed 0 warnings in `P172|evm-stateful`; keeps the direct-ABI
honesty boundary airtight with zero dead helpers.

**D5a — CLI surface: keep `morphic build --contract-from <file.morph>` for
stateless and pure-record contracts, and add optional `--state <TypeName>` to
emit a stateful storage contract (`_state`, `constructor`, `state()` getter,
mutating transitions, `view` queries, `internal pure` `_morphic_*` cores +
companion PCC bundles). Also pass module `types` into single-spec `morphic
build <file.morph> --target solidity` so pure-record single-spec builds work.**
*Grounds:* Non-breaking extension of 1.8's CLI; unambiguous when a module
declares multiple `Record` types; refuses invalid `--state` combinations by
name with nothing written.

**D6a — Synthesis engine & Z3 verifier posture: leave `src/synthesis/engine.rs`
and `src/verify/verifier.rs` untouched in 1.9.**
*Grounds:* All 11 specs across `SimpleVault` and `Escrow` already synthesize
and reach Tier-1 `Verified` today (`P172|exhibit`); `invariant(s) == true`
already verifies Tier-1 today (`P172|z3-types|helper_eq_true=Verified`); zero
risk to the 1,010 standing tests or Phase 94 `Constraint::Predicate` pins.

**D7a — Stateful proof-boundary NatSpec disclosure: carry the standing D8a
arithmetic/division disclosure PLUS an explicit stateful induction &
trust-boundary header on every `--state` contract.**
*Grounds:* Explicitly states what is proven (inductive `_state` updates via
pure `_morphic_*`, zero external calls/reentrancy, atomic EVM revert on
`require` / `Panic(0x11)`/`0x12`) and what is NOT generated (`msg.sender` /
RBAC access control, `payable` ETH handling).

**D8a — Stateful EVM harness (`tests/solidity_evm_runner.cjs`): extend
backward-compatibly with optional `ctorArgs`, `expectDeployRevert`, and
interleaved sequential `steps` (`call` / `revert`), reusing the pinned scratch
deps (`solc@0.8.28`, `@ethereumjs/evm@3.1.1`, `ethers@6.13.4`).**
*Grounds:* Verified live in `P172|evm-stateful`; zero new npm or Cargo
dependencies.

**D9a — Milestone shape, exhibits, budgets, and versioning: one milestone 1.9
(Phases 172–176), one 5-clause gate, two committed stateful exhibits
(`examples/contracts/simple_vault.morph` and `examples/contracts/escrow.morph`),
lockstep `1.9.0` stamped at Phase 176 only, zero new Cargo dependencies, all
standing budgets unmoved (`771,072 B` playground WASM, `76,800 B` npm,
`106,496 B` / `90,112 B` components, `12,288 B` / `295,000 B` registry).**

---

## 2. Milestone contents and explicit non-scope

**In scope (1.9, lockstep `1.9.0`):**
1. Module `types` threading across `src/api.rs`, `src/codegen/package.rs`, and
   `src/main.rs`, plus additive `types: Vec<TypeDef>` in `pcc::Bundle`
   (`bundleVersion: 1`), `pcc::produce_bundle_with_types`,
   `pcc::assemble_user_bundles`, and `pcc::verify_bundle` (Phase 173).
2. `Record` → Solidity `struct` emission (`FieldAccess`, `RecordLit`,
   on-demand `_morphic_eq_<Struct>`, `SpecExpr::Field` / `RecordLit` in
   `require(...)`), pure-record single-spec & `--contract-from` support,
   `--contract-from <file.morph> --state <TypeName>` stateful storage contract
   assembly, stateful NatSpec proof-boundary header, and committed exhibits
   `examples/contracts/simple_vault.morph` (6 specs) and
   `examples/contracts/escrow.morph` (5 specs) (Phase 174).
3. Backward-compatible stateful extensions to `tests/solidity_evm_runner.cjs`
   (`ctorArgs`, `expectDeployRevert`, sequential `steps`) and real Shanghai EVM
   multi-tx + atomic-rollback verification for `SimpleVault`, `Escrow`, and
   pure-record contracts (Phase 175).
4. Fresh 5-clause 1.9 gate instrument (`tests/phase176_gate.rs`), CI wiring,
   merge, and `v1.9.0` lockstep release stamp (Phase 176).

**Explicitly NOT in 1.9:**
- Imperative Morphic language extensions (`storage`, `mut`, `mapping`,
  `msg.sender`, `payable`, events, external contract calls).
- Native `U256`, `Address`, `Bytes32`, or $> i64::\text{MAX}$ literals.
- Modifying `src/synthesis/engine.rs` or `src/verify/verifier.rs` (including
  `Constraint::Predicate`, Z3 `Int::div`, or unsigned `U8..U64` assumptions).
- `List<Record>` (arrays of structs), cyclic/recursive `Record`s, or user-side
  `Record` emission in Rust/JS/WASM/C/Python targets.
- Adding `"solidity"` to `WinnerReport.renders` or the browser playground UI.
- Any new Cargo dependency in `Cargo.toml` / `Cargo.lock` or new npm harness
  package beyond `solc@0.8.28`, `@ethereumjs/evm@3.1.1`, `ethers@6.13.4`.

---

## 3. Module `types` plumbing & PCC `Bundle` contract (Phase 173)

1. **`src/api.rs`:**
   - `parse_and_find` and `parse_and_first` retain the full checked `Spec`
     (both `functions` and `types`).
   - `synthesize_spec` runs `SynthesisEngine::with_module_spec(playground_config(), module)`
     and `Verifier::with_module(module)`.
   - `verify_body` constructs `SpecIndex::from_module(&checked.spec)` and
     `Verifier::with_module(&checked.spec)`.
   - New `pub fn synthesize_seeded_module(module: &Spec, spec_name: &str, seed: u64)
     -> Result<SynthesisReport, StageError>` serves PCC re-verification over
     ASTs carrying `types`; existing `synthesize_seeded_functions` delegates to
     it with `types: Vec::new()`.
2. **`src/main.rs`:**
   - Single-spec `Command::Build` calls `synthesize_with_module_spec(&spec, opt_level, &type_checked.spec)`
     and `Verifier::with_module(&type_checked.spec)`.
3. **`src/pcc.rs` (`bundleVersion: 1` additive `types`):**
   - `Bundle` gains:
     ```rust
     #[serde(default, skip_serializing_if = "Vec::is_empty")]
     pub types: Vec<TypeDef>,
     ```
   - `pub fn produce_bundle_with_types(input: &BindingInput, types: &[TypeDef]) -> Result<Bundle, String>`;
     existing `produce_bundle(input)` delegates with `&[]`.
   - `assemble_user_bundles` parses the checked module's `types` and passes
     them to `produce_bundle_with_types` for every admitted spec.
   - `verify_bundle` threads `&bundle.types` into `reproduce`:
     - Shipped stdlib entries refuse non-empty `bundle.types` by name.
     - Tier-1 Pipeline reconstructs `Spec { functions: vec![spec], types, ... }`,
       runs `typeck::check`, and runs `api::synthesize_seeded_module`.
     - Tier-1 Encoder runs `check_encoder_crown_with_types`.
     - Tier-2 runs `typeck::check` on the reconstructed module whenever
       `!types.is_empty()` so tampered `types` are refused by name even under
       `--no-default-features`.
   - When `types.is_empty()`, JSON serialization omits `"types"`, preserving
     byte-for-byte identity across all 35 shipped `packages/bundles/` files
     (`267,156 B`).

---

## 4. Record → Solidity `struct` & `--state` contract layout (Phase 174)

### 4.1 Pure Record → Solidity `struct`
- A module's `TypeKind::Record` definitions (validated acyclic, all field types
  in the direct-ABI subset or another validated Record; `List<Record>` refused
  by name) emit in topological declaration order inside `contract <Name>`:
  ```solidity
  struct VaultState {
      int256 balance;
      int256 total_deposits;
      int256 total_withdrawn;
      bool paused;
  }
  ```
- Parameter / return / local type for `TypeRef::Named(S)` is `<S> memory`.
- `IRNode::FieldAccess { base, field }` and `SpecExpr::Field(base, field)` emit
  `<base>.<field>` (with Solidity keyword sanitization on identifiers).
- `IRNode::RecordLit` and `SpecExpr::RecordLit` emit named-field Solidity
  constructors: `VaultState({ balance: ..., total_deposits: ..., ... })`.
- Record equality (`==` / `!=`) emits an on-demand helper
  `_morphic_eq_<Struct>(<S> memory a, <S> memory b) internal pure returns (bool)`
  comparing fields recursively (using `keccak256(bytes(...))` for `String`,
  elementwise loop for scalar `List<T>`, recursive `_morphic_eq_*` for nested
  Records, `==` for scalars/bools). Emitted ONLY when referenced (zero dead
  code, zero `solc` warnings).
- Single-spec `codegen::solidity::generate_solidity_with_types(cand, types)`
  supports pure-record single-spec builds (used by `morphic build <file>
  --target solidity`), while `codegen::generate(cand, "solidity")` continues to
  refuse undeclared `Named` types by name (preserving 1.8 pins).

### 4.2 Stateful Contract Mode (`--contract-from <file> --state <StateType>`)
Given a module with declared `Record` `<StateType>`:
1. **Validation (hard refusal, nothing written on error):**
   - `--state` without `--contract-from` is refused by name.
   - `<StateType>` must be a declared `TypeKind::Record` in the module whose
     fields are all valid direct-ABI/acyclic-Record Solidity types.
   - Module must contain a `spec init(...) -> <StateType>` (the constructor
     initializer; `init` must NOT take `<StateType>` as its first parameter).
   - Every admitted spec must render cleanly with 0 unrenderable `require:`
     rows and 0 unsupported types/IR nodes.
2. **Function role classification:**
   - **Initializer (`name == "init"`, return type `<StateType>`):**
     - Pure core: `function _morphic_init(<params>) internal pure returns (<StateType> memory)`
     - Constructor: `constructor(<params>) { _state = _morphic_init(<args>); }`
   - **Transition (`name != "init"`, first param has type `<StateType>`, return type `<StateType>`):**
     - Pure core: `function _morphic_<name>(<StateType> memory <p0>, <rest>) internal pure returns (<StateType> memory)`
     - Public mutator:
       ```solidity
       function <name>(<rest>) public returns (<StateType> memory) {
           <StateType> memory _next = _morphic_<name>(_state, <rest_args>);
           _state = _next;
           return _next;
       }
       ```
   - **State query (first param has type `<StateType>`, return type `T != <StateType>`):**
     - Pure core: `function _morphic_<name>(<StateType> memory <p0>, <rest>) internal pure returns (<T>)`
     - Public view wrapper:
       ```solidity
       function <name>(<rest>) public view returns (<T>) {
           return _morphic_<name>(_state, <rest_args>);
       }
       ```
   - **Stateless helper (first param is NOT `<StateType>`, `name != "init"`):**
     - Emitted as `public pure` directly (usable standalone and internally).
3. **Storage & state getter:**
   - `<StateType> private _state;`
   - `function state() public view returns (<StateType> memory) { return _state; }`
     (refuse by name if a user spec is already named `state` to prevent
     selector collision).
4. **Companion PCC bundles:**
   - Every admitted spec (including `init`, every transition, every view, every
     stateless helper) produces a companion `<entry>.bundle.json` (`bundleVersion: 1`
     with `"types"`), and its NatSpec provenance (`tier`, `verdictBasis`,
     `battery`, `bundle`, `bundleSha256`) is attached to the public entrypoint /
     constructor in `<Module>.sol`.

---

## 5. CLI surface & committed stateful exhibits (Phase 174)

- `morphic build --contract-from <file.morph> [--state <TypeName>] [--out <dir>] [--seed <u64>]`
  - Without `--state`: emits stateless or pure-record `<Module>.sol` +
    companion `.bundle.json` files (100% compatible with 1.8).
  - With `--state <TypeName>`: emits stateful `<Module>.sol` + companion
    `.bundle.json` files (carrying `"types"`).
- Committed exhibits (registered in `tests/phase129_checker.rs`'s corpus pin):
  1. `examples/contracts/simple_vault.morph` (`SimpleVault`, state `VaultState`,
     6 specs: `invariant`, `init`, `deposit`, `withdraw`, `set_paused`,
     `available` — all Tier-1 `Verified`).
  2. `examples/contracts/escrow.morph` (`Escrow`, state `EscrowState`,
     5 specs: `init`, `fund`, `release`, `refund`, `is_settled` — all Tier-1
     `Verified`).

---

## 6. Stateful proof-boundary NatSpec disclosure (D7a)

Every `--state` generated contract header carries the standing D8a disclosure
PLUS:
- Storage `_state` is initialized solely by `_morphic_init` in `constructor`
  and mutated solely by pure `_morphic_<transition>(_state, ...)` wrappers.
- No external calls, `delegatecall`, `payable` ETH transfers, or access control
  (`msg.sender` / `onlyOwner`) are synthesized; wrap or inherit the generated
  contract to enforce caller roles or token transfers.
- Any `require(...)` failure or 256-bit `Panic(0x11)`/`0x12` atomically reverts
  the EVM transaction and leaves `_state` unchanged.

---

## 7. Stateful Node EVM harness (Phase 175)

`tests/solidity_evm_runner.cjs` gains backward-compatible support for:
- `spec.ctorArgs` (optional array encoded via `iface.encodeDeploy`)
- `spec.expectDeployRevert` (optional `{ expectReason?, expectPanic? }` to
  assert constructor `require(...)` / `Panic` reverts on invalid initial state)
- `spec.steps` (optional ordered list of `{ kind: "call" | "revert", fn, args,
  expect?, expectReason?, expectPanic? }` executed sequentially against the
  same deployed `@ethereumjs/evm` storage instance, proving storage
  persistence across transactions AND atomic storage rollback on revert).
- All 1.8 `calls`/`reverts` plans continue working unchanged; CI's Solidity EVM
  step runs both 1.8 (`phase170_evm_harness`) and 1.9 (`phase175_stateful_evm`)
  plus the 1.9 gate (`phase176_gate`).

---

## 8. The 1.9 gate (frozen — NEVER amend)

Five clauses, verified on the final gate tree with fresh instruments
(`tests/phase176_gate.rs`):

1. **Clause 1 — Module `types` & PCC Record re-verification:** `SimpleVault`
   (6 specs) and `Escrow` (5 specs) assemble via the shipped CLI
   `morphic build --contract-from ... --state ...`, emitting `<Module>.sol`
   plus 11 `bundleVersion: 1` companion `.bundle.json` files carrying `"types"`
   whose SHA-256 digests match the NatSpec provenance lines; `morphic
   verify-bundle` independently re-verifies all 11 (Tier-1 under Z3; honest
   Tier-2 + Tier-1 `unexamined` refusal without Z3); tampering with either
   `types` (dropping/renaming a field) or `body` is refused by name; all 35
   shipped `packages/bundles/` stdlib bundles remain byte-identical (`267,156 B`,
   no `"types"` key).
2. **Clause 2 — Solidity `struct`, `--state` emission & honesty refusals:**
   `SimpleVault.sol`, `Escrow.sol`, and a pure-record (including nested struct
   + struct `Eq`) contract render cleanly with D8a + D7a NatSpec headers and
   zero `require(true)`; invalid `--state` inputs (missing `--contract-from`,
   undeclared state type, missing `init`, cyclic struct, `List<Record>`,
   unsupported field type `Float`/`Option`, spec named `state`) all refuse by
   name with nothing written; `WinnerReport.renders` stands at 6.
3. **Clause 3 — Real `solc@0.8.28` zero-warning compilation:** Freshly
   CLI-assembled `SimpleVault.sol`, `Escrow.sol`, and the pure-record / nested
   struct exhibit all compile under `solc@0.8.28` (`shanghai`) with **0 errors
   and 0 warnings**.
4. **Clause 4 — Real Shanghai EVM stateful execution & atomic rollback:**
   - `SimpleVault`: invalid constructor (`-1`) reverts; valid constructor (`100`)
     deploys; sequential `deposit(250)` → `available()==350` → `invariant()==true`
     → reverting `withdraw(999)` leaves `state()==[350,350,0,false]` (atomic
     rollback!) → `set_paused(true)` → `available()==0` + reverting
     `deposit(10)` & `withdraw(10)` → `set_paused(false)` → `withdraw(350)` →
     `state()==[0,350,350,false]` & `invariant()==true`.
   - `Escrow`: invalid constructor (`0`) reverts; valid constructor (`500`)
     deploys; reverting `release()` before `fund()` leaves `is_settled()==false`;
     `fund()` → reverting duplicate `fund()` → `release()` → `is_settled()==true`
     → reverting `refund()` (mutual exclusion!) & reverting double `release()`;
     second deployed instance proves `fund()` → `refund()` → `is_settled()==true`
     → reverting `release()`.
   - Pure-record + nested struct + struct equality exhibit executes accurately
     on Shanghai EVM.
5. **Clause 5 — Footprint, standing budgets, CI, and `v1.9.0` lockstep:**
   Zero new Cargo dependencies since `v1.8.0` (standing-13 unchanged,
   `Cargo.lock` package set identical); zero new npm harness packages; all
   standing budgets unmoved (`≤ 771,072 B` playground WASM, `≤ 76,800 B` npm,
   `≤ 106,496 B` / `≤ 90,112 B` WASM components, `≤ 12,288 B` / `≤ 295,000 B`
   registry); CI runs the stateful EVM tests + 1.9 gate green; all
   version-bearing surfaces stand in lockstep at `1.9.0`; `npm publish
   --dry-run` and `cargo publish --dry-run` exit 0; all three frozen test
   suites verified solo; `0` tracked files with `w/crlf`.

**Closing line:** *"1.9 closes when Morphic compiles pure state-transition specs
over module Records into zero-warning Solidity storage contracts whose
constructors, mutating transitions, and view queries preserve their Z3-proven
invariants on a real Shanghai EVM — rolling back storage atomically on every
violated precondition — with every transition backed by an independently
re-verifiable `bundleVersion: 1` PCC receipt."*

---

## 9. Phase plan

- **Phase 173 (branch `feat/ikonik-19-173-freeze-types-pcc`):** Freeze this
  document + thread `types` through `api`, `package`, `main` + additive
  `types` in `pcc::Bundle` (`bundleVersion: 1`).
- **Phase 174 (branch `feat/ikonik-19-174-solidity-stateful`):** `Record` →
  Solidity `struct` emitter + `--state <TypeName>` stateful contract assembly +
  committed `SimpleVault` & `Escrow` exhibits.
- **Phase 175 (branch `feat/ikonik-19-175-stateful-evm`):** Extend
  `tests/solidity_evm_runner.cjs` + real Shanghai EVM stateful execution,
  persistence, and atomic-rollback suite (`tests/phase175_stateful_evm.rs`).
- **Phase 176 (branch `feat/ikonik-19-176-gate-merge`):** Fresh 5-clause 1.9
  gate (`tests/phase176_gate.rs`), CI wiring, `v1.9.0` lockstep stamp, publish
  `--dry-run`, PR + green CI + merge + tag `v1.9.0`.
