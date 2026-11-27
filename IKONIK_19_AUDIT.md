# IKONIK 19 AUDIT — Stateful Verified Smart Contracts (`Record` → `struct` + `--state`), measured (Phase 172)

**What this is.** A scope audit of **1.9 — Stateful Verified Smart Contracts**
(`Record` → Solidity `struct` and invariant-preserving stateful storage contracts
on top of `--target solidity`), the second milestone on Morphic's **Ikonik** rung
following 1.8 (`v1.8.0`, Phases 167–171). In 1.8, Morphic proved pure/view
Solidity math (`DeFiMath` + 18 direct-ABI stdlib entries) end-to-end through Z3,
PCC bundles, `solc@0.8.28`, and `@ethereumjs/evm@3.1.1`, while explicitly
deferring `Record` → `struct` emission and stateful storage contracts
([`IKONIK_18_SCOPE.md`](IKONIK_18_SCOPE.md) §2). This audit measures what
already exists across `src/spec/`, `src/synthesis/`, `src/verify/`, `src/api.rs`,
`src/pcc.rs`, `src/codegen/solidity.rs`, and `tests/solidity_evm_runner.cjs`
today, where every real boundary lies, and which stateful DeFi contract exhibits
already synthesize and Z3-verify at Tier-1 (`Verified`).

**Method.** The tree as it stands at `v1.8.0` (`master` at `fb02782`, branch
`docs/ikonik-19-172-audit`): read-only codebase inspection where reading settles
a fact, and 8 executable probes in
[`tests/phase172_stateful_solidity_probes.rs`](tests/phase172_stateful_solidity_probes.rs)
where a claim needs live measurement. Every empirical claim below carries its
`P172|` output line or exact `file:line` citation. **Zero product code was
modified.**

**Headline.** **No core language, synthesis, or Z3 premise fails — stateful
verified smart contracts modeled as pure state transitions `f(s: State, ...) ->
State` + `init(...) -> State` + read-only queries `q(s: State, ...) -> T` fit
directly onto v1.8.0's compiler with ZERO new Morphic syntax, ZERO changes to
the synthesis engine or Z3 verifier, and ZERO new Cargo or npm dependencies.**
All **11 functions** across two realistic stateful DeFi exhibits
(`SimpleVault` — 6 specs; `Escrow` — 5 specs) ALREADY synthesize via
`SynthesisEngine::with_module_spec`, verify at **Tier-1 (`Verified`)** via
`Verifier::with_module`, and pass **100%** of their in-spec batteries today!

Four concrete plumbing/codegen gaps were measured and shape the D-list:

1. **Module `types: Vec<TypeDef>` are dropped at every user-facing API and CLI
   entry point:** `SynthesisEngine::with_module_spec(&Spec)` (`engine.rs:595`)
   and `Verifier::with_module(&Spec)` (`verifier.rs:105`) already exist and
   verify `Record` specs at Tier-1 (`P172|z3-types|with_module=Verified`), but
   `api::parse_and_find`, `api::parse_and_first`, `api::synthesize_spec`,
   `api::verify_body`, `package::admit_user_specs`, and `src/main.rs` all
   discard `checked.spec.types`, causing Z3 to bind every `Record` as
   `Sym::Opaque` (`P172|z3-types|without_types=Inconclusive`,
   `P172|synth|case_f_current_api_drops_types=ok(status=Inconclusive,battery=0/1)`).
2. **PCC `Bundle` (`bundleVersion: 1`, `src/pcc.rs:103, 128–156`) drops
   `TypeDef`s:** `irtext::write_ir` / `parse_ir` (`morphic-ir/1`) already
   round-trip `IRNode::RecordLit` and `IRNode::FieldAccess` cleanly
   (`P172|pcc-boundary|irtext_roundtrip=ok`), but `pcc::produce_bundle` fails
   because `Bundle` carries no `types` field and `pcc::module_functions` wraps
   user specs in `Spec { types: Vec::new(), ... }`
   (`produce_bundle_err="deposit: the bundle's spec does not check: Type error:
   In spec 'deposit': postcondition: Record literal names undeclared type
   'VaultState'"`).
3. **Solidity emitter (`src/codegen/solidity.rs`, 1,494 lines) currently
   hard-refuses `Record` types, `FieldAccess`, `RecordLit`, and emits only
   stateless `public pure` functions:** measured in `P172|solidity-refusal`
   (`Invalid IR: target "solidity" does not support type 'VaultState'`).
4. **Measured synthesis & constraint idioms (no surprises in build phases):**
   - Whole-record equations (`output == VaultState { ... }`) + extra `ensure:`
     invariant rows synthesize and verify Tier-1 (`P172|synth|case_a`).
   - 2-row complementary guards (`s.paused == true || ...`,
     `s.paused != true || ...`, or `>` / `<=`) synthesize and verify Tier-1 for
     both record-returning and scalar-returning specs (`P172|synth|case_b`,
     `case_e`), while a 3rd postcondition trips `complementary_guard_body`'s
     `len() != 2` check (`engine.rs:4639`, `case_b2`), and unconditional
     fieldwise-only specs (`output.a == ...` without whole-record literal or
     guards) are declined by `record_completion_body` (`engine.rs:4938`,
     `case_c`, `case_d`).
   - Helper-predicate calls written as `require: invariant(s) == true` /
     `ensure: invariant(output) == true` ALREADY inline and verify at Tier-1
     (`P172|z3-types|helper_eq_true=Verified`), whereas bare
     `require: invariant(s)` parses as `Constraint::Predicate` which
     `verifier.rs:6078` intentionally declines (`helper_bare=Inconclusive`,
     pinned by Phase 94 tests at `verifier.rs:12514`).

---

## 1. Record AST, Typechecker, Evaluator, and IR Readiness

- **Module-wide `type` declarations (`src/spec/ast.rs:11–17, 386–406`;
  `src/spec/parser.rs:123–126, 1076–1111`):** Multi-spec `.morph` modules
  already parse `type VaultState = { balance: Int, ... }` at module scope and
  share every `TypeDef` across all `spec` functions in the file.
- **Record expressions & tests (`src/spec/parser.rs:670–698, 819–846,
  1012–1060`; `src/spec/typeck.rs:24–75, 421–428, 647–776`):** Named record
  literals `VaultState { ... }`, postfix field chains `o.inner.a`, nested
  records, list/string fields, and multi-argument tuple test rows
  `input: (VaultState { ... }, 250)` all parse, typecheck, and evaluate cleanly
  (`eval.rs:859–891, 2086–2205`).
- **Probe 1 (`p172_record_module_parse_typeck_and_eval`):**
  `P172|parse-typeck-eval|SimpleVault types=1 funcs=6 deposit_eval=1/1 nested_eval=1/1`.
- **IR & `irtext` (`src/synthesis/engine.rs:357–371`; `src/synthesis/irtext.rs:405–420,
  1025–1050`):** `IRNode::FieldAccess` (kind 28) and `IRNode::RecordLit` (kind
  29) already exist and round-trip cleanly through `morphic-ir/1`
  (`P172|pcc-boundary|irtext_roundtrip=ok irtext_bytes=279`). Note:
  `Value::Record` equality in `eval.rs:125–133` compares `fields` vec in
  written order, whereas Z3 `sym_record_eq` (`verifier.rs:3283–3301`) compares
  fields by name (order-independent); specs writing record fields in declared
  order agree identically across both.

---

## 2. Z3 Verifier & Module-Type Plumbing Gap

- **Flat per-field symbolic encoding (`src/verify/verifier.rs:1386, 1748–1851,
  2074–2113, 2782–2810, 3175–3301`; `src/verify/encodable.rs:101, 516–525,
  645–677`):** `Verifier::with_module(&Spec)` expands `TypeRef::Named` via
  `SpecIndex::record_fields` up to depth `MAX_FRESH_DEPTH = 8` into fresh Z3
  field constants (`s.balance`, `s.paused`, …), supporting `FieldAccess`,
  `RecordLit`, fieldwise `If` (`sym_ite`), record `Eq`/`Neq`, and `require:` /
  `ensure:` over `s.field` and `output.field` at Tier-1 (`Verified`).
- **Probe 2 (`p172_z3_with_vs_without_module_types_and_helper_invariant`):**
  `P172|z3-types|with_module=Verified without_types=Inconclusive helper_bare=Inconclusive helper_eq_true=Verified req0_ast=Predicate("invariant", [Var("s")])`.
- **Where `types` are dropped today:**
  - `src/api.rs:497–530` (`parse_and_find`), `561–588` (`parse_and_first`),
    `608–612` (`synthesize_spec`), `274` (`verify_body`).
  - `src/codegen/package.rs:852` (`admit_user_specs` → `api::synthesize_seeded_spec_winner`).
  - `src/main.rs:908–920` (`morphic build <file>`).
  - `src/codegen/solidity.rs:1317–1494` (`assemble_user_contract` parses the
    module for `parsed.name` but discards `parsed.types`).
- **Helper invariant finding:** Because `Constraint::Predicate` is pinned to
  decline in `verifier.rs:6078` (`phase94`, `verifier.rs:12514`), writing a
  reusable module invariant call as `require: invariant(s) == true` and
  `ensure: invariant(output) == true` parses as `Constraint::Expr(BinOp::Eq)`
  and **verifies Tier-1 today** without modifying a single line of
  `src/verify/verifier.rs`!

---

## 3. Synthesis Seeding Boundaries & Candidate Stateful Exhibits

- **Probe 3 (`p172_record_synthesis_seeding_boundaries`):**
  - `P172|synth|case_a_whole_rec_plus_inv=("Verified", 1, 1, "ConstraintInduced { kind: \"equation\" }")`
  - `P172|synth|case_b_guarded_whole_rec_2rows=("Verified", 2, 2, "ConstraintInduced { kind: \"complementary_guard\" }")`
  - `P172|synth|case_b2_guarded_whole_rec_3rows=("Inconclusive", 0, 2, "Mutation { parent_id: 0, mutation_kind: \"random_seed\" }")`
  - `P172|synth|case_c_fieldwise_only=("Inconclusive", 0, 1, "Mutation { parent_id: 0, mutation_kind: \"random_seed\" }")`
  - `P172|synth|case_d_fieldwise_plus_inv=("Inconclusive", 0, 1, "Mutation { parent_id: 0, mutation_kind: \"random_seed\" }")`
  - `P172|synth|case_e_guarded_scalar_query=("Verified", 2, 2, "ConstraintInduced { kind: \"complementary_guard\" }")`
  - `P172|synth|case_f_current_api_drops_types=ok(status=Inconclusive,battery=0/1)`
  - *Parser note measured during probe drafting:* a constraint line starting
    with `!` (such as `!s.paused || output == 0` or `!(x <= cap) || ...`)
    parses `!` at `Constraint::Not` precedence before `||`, rather than as
    `Constraint::Expr(BinOp::Or(UnaryOp::Not(..), ..))`. Comparison/equality
    complements (`s.paused == true` / `s.paused != true`, `a > b` / `a <= b`)
    parse cleanly as `Constraint::Expr` and trigger `complementary_guard`.
- **Probe 6 (`p172_stateful_exhibits_end_to_end_synthesis_and_z3`):** All 11
  specs across two stateful DeFi contracts synthesize and reach **Tier-1
  `Verified`** with 100% battery pass using `SynthesisEngine::with_module_spec`
  + `Verifier::with_module`:
  - `P172|exhibit|SimpleVault::invariant role=view status=Verified battery=3/3/3 requires=0 ensures=1`
  - `P172|exhibit|SimpleVault::init role=constructor status=Verified battery=2/2/2 requires=1 ensures=3`
  - `P172|exhibit|SimpleVault::deposit role=transition status=Verified battery=1/1/1 requires=6 ensures=3`
  - `P172|exhibit|SimpleVault::withdraw role=transition status=Verified battery=2/2/2 requires=7 ensures=3`
  - `P172|exhibit|SimpleVault::set_paused role=transition status=Verified battery=1/1/1 requires=4 ensures=2`
  - `P172|exhibit|SimpleVault::available role=view status=Verified battery=2/2/2 requires=1 ensures=2`
  - `P172|exhibit|Escrow::init role=constructor status=Verified battery=1/1/1 requires=1 ensures=3`
  - `P172|exhibit|Escrow::fund role=transition status=Verified battery=1/1/1 requires=4 ensures=3`
  - `P172|exhibit|Escrow::release role=transition status=Verified battery=1/1/1 requires=4 ensures=3`
  - `P172|exhibit|Escrow::refund role=transition status=Verified battery=1/1/1 requires=4 ensures=3`
  - `P172|exhibit|Escrow::is_settled role=view status=Verified battery=3/3/3 requires=0 ensures=1`

---

## 4. PCC Bundle Boundary (`src/pcc.rs`)

- **Probe 4 (`p172_pcc_and_irtext_record_boundary`):**
  - Under `z3-support` (Tier-1): `P172|pcc-boundary|bundle_version=1 irtext_roundtrip=ok irtext_bytes=279 produce_bundle_err="deposit: the bundle's spec does not check: Type error: In spec 'deposit': postcondition: Record literal names undeclared type 'VaultState'"`.
  - Under `--no-default-features` (Tier-2): `P172|pcc-boundary-noz3|bundle_version=1 irtext_roundtrip=ok irtext_bytes=279 tier2_skipped_typeck=true` (Tier-2 skips `typeck::check` and evaluates dynamically, still losing `TypeDef`s so the resulting bundle cannot be re-verified at Tier-1 under Z3).
- **Probe 8 (`p172_standing_budgets_and_footprint`):**
  `P172|standing|bundles_files=35 bundles_bytes=267156 solidity_rs_lines=1494 bundle_version=1`.
- **Backward-compatible path:** Adding
  `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub types: Vec<TypeDef>`
  to `pcc::Bundle` (and `BindingInput`), and threading `types` into
  `pcc::module_functions`, `pipeline_crown`, and `check_encoder_crown`, keeps
  all 35 shipped `packages/bundles/*.bundle.json` files (267,156 B) and all
  1.8 `DeFiMath` bundles **byte-for-byte identical** under `bundleVersion: 1`,
  while enabling full offline `morphic verify-bundle` Tier-1 re-verification
  for Record-carrying and stateful contract bundles.

---

## 5. Solidity Emitter & Stateful EVM Harness Readiness

- **Probe 5 (`p172_solidity_emitter_current_record_refusals`):**
  `P172|solidity-refusal|single="Invalid IR: target \"solidity\" does not support type 'VaultState' (direct-ABI subset only; IKONIK_18_SCOPE §3.1)"`
  and `assemble_user_contract` refuses every `SimpleVault` spec as `Inconclusive`
  because `admit_user_specs` drops `types`.
- **Probe 7 (`p172_evm_stateful_storage_and_rollback_probe`):** Compiled and
  executed a live stateful `ProbeVault` contract (`struct VaultState`,
  `VaultState private _state`, `constructor(int256)`, `state()` view getter,
  `public` mutating transitions wrapping `internal pure` `_morphic_*` cores,
  and `public view` `available()`) against the existing scratch harness
  (`target/solidity-harness/`, `solc@0.8.28`, `@ethereumjs/evm@3.1.1`,
  `ethers@6.13.4`):
  `P172|evm-stateful|solc=0.8.28+commit.7893614a.Emscripten.clang warnings=0 bad_ctor_reverted=true avail=350 state=[350,350,0,false]`.
  Confirmed:
  1. `solc@0.8.28` compiles the generated stateful pattern with **0 errors and 0 warnings**.
  2. Constructor `require(...)` reverts cleanly on invalid initial state (`initial_deposit = -1`).
  3. `@ethereumjs/evm@3.1.1` persists storage mutations across sequential `runCall` invocations (`100 + 250 = 350`).
  4. A reverting transition (`withdraw(999)`) rolls back storage atomically (`available()` remains `350`, `state()` remains `[350, 350, 0, false]`).
- **Runner delta (`tests/solidity_evm_runner.cjs`, 209 lines):** Only needs
  three small additive JSON fields: `ctorArgs` (encoded via
  `iface.encodeDeploy`), `expectDeployRevert`, and sequential `steps`
  (interleaving `call` and `revert` steps against the same deployed contract
  instance). All 1.8 `calls`/`reverts` plans remain untouched.

---

## 6. Footprint, Budgets, and `wasm-playground` Isolation

- **Zero new Cargo dependencies** (standing-13 in `Cargo.toml` unchanged) and
  **zero new npm harness packages** (same `solc@0.8.28`,
  `@ethereumjs/evm@3.1.1`, `ethers@6.13.4` in scratch `target/solidity-harness/`).
- **Playground WASM budget (`≤ 771,072 B`):** `src/codegen/solidity.rs` is
  gated behind `#[cfg(not(feature = "wasm-playground"))]`, adding **0 bytes**
  to `crates/morphic-wasm`. Threading `types` through `src/api.rs` uses
  already-linked `SpecIndex::from_module`, with negligible/zero WASM growth
  (measured at the 1.9 gate).
- All standing budgets (`76,800 B` npm, `106,496 B` / `90,112 B` WASM
  components, `12,288 B` / `295,000 B` registry, `267,156 B` shipped bundles)
  remain untouched.

---

## 7. The D-list (decisions to freeze in `IKONIK_19_SCOPE.md`)

### D1 — Stateful contract architecture & Morphic language surface
- **(a) Recommended: Pure state-transition specs over a module `Record` type —
  zero new Morphic syntax.** A stateful module names one state `Record` type
  `S`, defines `spec init(...) -> S` (emitted as `constructor` initializing
  `S private _state = _morphic_init(...)`), transitions `spec f(s: S, ...args)
  -> S` (emitted as `public returns (S memory)` writing `_state = next`), and
  queries `spec q(s: S, ...args) -> T` (`T != S`, emitted as `public view
  returns (T)` reading `_state`), plus an auto-generated
  `function state() public view returns (S memory)`. Every pure Morphic spec
  remains verbatim as `internal pure` `_morphic_<name>(...)` (1-to-1 with its
  Z3-verified IR and companion PCC bundle).
  *Grounds:* Zero parser/language churn; inductive invariant preservation holds
  by construction (base case `constructor`, inductive step pure transition +
  atomic EVM revert); reentrancy is structurally impossible; confirmed 0
  `solc` warnings in `P172|evm-stateful`.
- **(b)** Add imperative `storage`/`mut`/`msg.sender`/`payable` syntax to
  Morphic (XL language & verifier overhaul).
- **(c)** Pure `Record` → `struct` emission only, without storage/constructor
  wrappers (misses stateful smart contracts).

### D2 — Threading module `types: Vec<TypeDef>` through API, CLI, and `admit_user_specs`
- **(a) Recommended: Preserve `checked.spec.types` through `src/api.rs`,
  `src/codegen/package.rs` (`admit_user_specs`), and `src/main.rs`
  (`morphic build`), constructing `SynthesisEngine::with_module_spec` and
  `Verifier::with_module` whenever the parsed module carries types.**
  *Grounds:* Fixes the exact root cause measured in `P172|z3-types` and
  `P172|synth|case_f` across every entry point at once; zero behavior change
  for type-free modules (`types.is_empty()`).
- **(b)** Wire `types` only inside `solidity.rs` (leaves `morphic build` and
  `api::synthesize_seeded` inconsistent for Record modules).

### D3 — PCC `Bundle` representation for `TypeDef`-carrying specs (`src/pcc.rs`)
- **(a) Recommended: Keep `bundleVersion: 1` with an additive optional field
  `#[serde(default, skip_serializing_if = "Vec::is_empty")] pub types:
  Vec<TypeDef>` on `Bundle` (and `BindingInput`), threaded into
  `pcc::module_functions`, `pipeline_crown`, and `check_encoder_crown`.**
  *Grounds:* All 35 shipped stdlib bundles (`267,156 B`) and all 1.8 `DeFiMath`
  bundles stay byte-for-byte identical, while Record/stateful contract bundles
  carry their `TypeDef`s and independently re-verify at Tier-1 under
  `morphic verify-bundle`.
- **(b)** Bump `BUNDLE_VERSION` to `2` (forces churning all 35 shipped bundles
  and breaks 1.4/1.7/1.8 consumers).
- **(c)** Skip PCC bundles for stateful contracts (breaks Morphic's core PCC
  honesty contract).

### D4 — Record → Solidity `struct` type, expression, and IR contract (`src/codegen/solidity.rs`)
- **(a) Recommended: Map module `TypeKind::Record` (with direct-ABI scalar /
  `String` / scalar `List<T>` fields and acyclic nested Records) to Solidity
  `struct <Name> { ... }` (`SolValTy::Struct(String)`), supporting
  `FieldAccess`, `RecordLit` (named-field syntax `Name({ f: v, ... })`),
  on-demand `_morphic_eq_<Struct>` for record `Eq`/`Neq`, and
  `SpecExpr::Field` / `SpecExpr::RecordLit` in `require(...)`; hard-refuse
  undeclared `Named`, cyclic/recursive structs, `List<Record>`, and all
  unsupported field types (`Float`, `Char`, `Option`, `Result`, `Map`, `Set`,
  `Function`) by name.**
  *Grounds:* Covers all direct-ABI single and nested structs cleanly with 0
  `solc` warnings and zero dead helpers.
- **(b)** Flat scalar-only struct fields (excludes nested records even though
  parse/typeck/eval/Z3 already support them).

### D5 — CLI surface for pure-record vs stateful contract assembly
- **(a) Recommended: Keep `morphic build --contract-from <file.morph>` for
  stateless and pure-record contracts, and add optional `--state <TypeName>`
  (`morphic build --contract-from <file.morph> --state <TypeName>`) to enable
  stateful storage contract assembly.** Refuses by name if `--state` is used
  without `--contract-from`, if `<TypeName>` is not a declared `Record`, if
  `init` is absent or does not return `<TypeName>`, or if a module spec uses
  an unsupported type or unrenderable `require:`. Also support pure-record
  rendering in single-spec `morphic build <file.morph> --target solidity` by
  passing module `types` into the Solidity renderer.
  *Grounds:* Clean, non-breaking extension of 1.8's CLI; unambiguous when a
  module declares multiple `Record` types (e.g., state + helper struct).
- **(b)** Separate `--stateful-contract-from` flag (duplicates the entire
  mutually-exclusive flag matrix in `src/main.rs`).
- **(c)** Auto-detect stateful mode from the presence of any `Record` (breaks
  users who want a pure contract with struct arguments).

### D6 — Synthesis engine and Z3 verifier posture
- **(a) Recommended: Leave `src/synthesis/engine.rs` and
  `src/verify/verifier.rs` untouched in 1.9** (all 11 specs in `SimpleVault`
  and `Escrow` already synthesize and reach Tier-1 `Verified` today;
  `invariant(s) == true` already inlines and verifies Tier-1 today), and
  document the measured spec idioms (whole-record equations, 2-row
  comparison/equality complementary guards, `invariant(s) == true`).
  *Grounds:* Zero risk to the 1,010 standing tests, Z3 timeout margins, or
  Phase 94 `Constraint::Predicate` pins.
- **(b)** Relax `complementary_guard_body` (`len() != 2`) and
  `record_completion_body` (`n_rows == 0`) in `engine.rs` during 1.9 (broader
  surface, unnecessary for the stateful exhibits, can be a standalone follow-up
  if needed).

### D7 — Stateful proof-boundary & trust-model NatSpec disclosure (extending D8a)
- **(a) Recommended: Emit the standing D8a arithmetic/division disclosure PLUS
  an explicit stateful induction & trust-boundary header on every `--state`
  contract:** (1) `_state` is initialized solely by `_morphic_init` in
  `constructor` and updated solely via pure `_morphic_*` transitions; (2) no
  external calls, `payable` ETH handling, or `msg.sender` access control are
  generated (compose/inherit for RBAC); (3) any `require(...)` failure or
  256-bit `Panic(0x11)`/`0x12` atomically reverts the transaction leaving
  `_state` unchanged; (4) D8a $\mathbb{Z}$ vs 256-bit / negative div-mod
  boundary still applies.
  *Grounds:* Preserves Morphic's no-lies honesty discipline on stateful
  contracts.

### D8 — Stateful EVM verification harness (`tests/solidity_evm_runner.cjs`)
- **(a) Recommended: Extend `tests/solidity_evm_runner.cjs` backward-compatibly
  with `ctorArgs`, `expectDeployRevert`, and interleaved `steps` (`call` /
  `revert`), reusing the exact pinned scratch deps (`solc@0.8.28`,
  `@ethereumjs/evm@3.1.1`, `ethers@6.13.4`) and wiring stateful contract EVM
  tests into CI.**
  *Grounds:* Verified live in `P172|evm-stateful`; proves constructor revert,
  persistent storage across transactions, `view` queries, and atomic rollback
  on revert with zero new dependencies.

### D9 — Milestone shape, exhibits, and versioning (`v1.9.0`)
- **(a) Recommended: One milestone 1.9 (Phases 172–176), one 5-clause gate,
  two committed stateful exhibits (`examples/contracts/simple_vault.morph` and
  `examples/contracts/escrow.morph`), lockstep `1.9.0` stamped at Phase 176
  only, zero new Cargo dependencies, all standing budgets unmoved.**
  - **Phase 172 (this audit):** `tests/phase172_stateful_solidity_probes.rs` +
    `IKONIK_19_AUDIT.md` (zero product code).
  - **Phase 173 (Freeze + Plumbing):** `IKONIK_19_SCOPE.md` + `types` threading
    in `api`/`package`/`main` + additive `types` in PCC `Bundle`.
  - **Phase 174 (Emitter + Exhibits):** Record → Solidity `struct` + `--state`
    stateful contract assembly + `examples/contracts/simple_vault.morph` &
    `examples/contracts/escrow.morph`.
  - **Phase 175 (Stateful EVM Harness):** `solidity_evm_runner.cjs` stateful
    extensions + real Shanghai EVM multi-tx & rollback verification tests.
  - **Phase 176 (Gate + Release Stamp):** Fresh 5-clause 1.9 gate instrument,
    CI update, `v1.9.0` lockstep stamp, publish `--dry-run`, PR + green CI +
    merge.

---

## 8. Solo 3-Suite Verification Record (Audit Tree — Zero Product Code Modified)

Baselines on `v1.8.0` (`master @ fb02782`): **1010 / 1010 / 865** + **8 / 8 / 7**
new Phase 172 probes (`p172_z3_with_vs_without_module_types_and_helper_invariant`
is `#[cfg(feature = "z3-support")]`-gated) = **1018 / 1018 / 872**.

- **`--no-default-features` (`no-z3`):** **872 passed / 0 failed / 22 ignored**
  (7/7 Phase 172 probes green; `suite_no-z3.log`).
- **`default` (`cargo test --no-fail-fast`):** **1015 passed / 3 failed / 29
  ignored** (8/8 Phase 172 probes green; `phase166_gate` 8/8 green incl.
  `p166_clause4`; the 3 failures are standing Z3-timeout load flips on
  `list_fold` / `list_sum` under thermal/CPU load: `phase137_tier2_standings`,
  `phase142_the_fold_three_crowned`, `phase143_the_rest_stand` — all 3 binaries
  re-verified **green solo single-threaded**: `phase137_encoder_audit` 7/7,
  `phase142_fold_form` 6/6, `phase143_uf_composition` 8/8).
- **`--features bootstrap-codegen`:** **1015 passed / 3 failed / 29 ignored**
  (8/8 Phase 172 probes green; `phase143_uf_composition` 8/8 green; the 3
  failures are the same `list_fold` Z3-timeout load flip class:
  `phase142_the_fold_three_crowned`, `phase144_clause1_the_fifteen_verified_and_battery_exact`,
  `p166_clause4_the_catalog_is_consistent_and_receipts_equal_reproductions` —
  `phase142_fold_form` 6/6 and `phase144_gate_merge` 4/4 re-verified **green
  solo single-threaded**, and `p166_clause4` passed green in the `default`
  run on this identical tree).
- **Line endings:** `0` tracked files with `w/crlf`.

