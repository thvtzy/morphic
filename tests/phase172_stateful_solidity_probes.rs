//! Phase 172 — Ikonik II (`v1.9.0`: Stateful Verified Smart Contracts)
//! scope audit probes, measured against master (`fb02782`, v1.8.0).
//! Zero product code is modified; every empirical claim in
//! `IKONIK_19_AUDIT.md` carries one of this file's `P172|` lines or
//! an exact file/line citation.
//!
//! What is measured, in order:
//! 1. Multi-spec Record module parse, typecheck, and interpreter
//!    evaluation (including nested records and multi-arg tuple tests).
//! 2. Z3 verification of stateful Record transitions WITH module types
//!    (`Verifier::with_module`) vs WITHOUT (`Verifier::with_specs`),
//!    including whether Z3 inlines a module-level `invariant(s)` helper
//!    inside `require:` and `ensure:`.
//! 3. Synthesis seeding boundaries on Record specs:
//!    - Whole-record equation (`output == VaultState { ... }`) + extra
//!      invariant postconditions
//!    - Complementary 2-branch guarded whole-record equation
//!    - Fieldwise-only equations (`output.f == ...` without guards)
//!    - Fieldwise equations + extra invariant postcondition
//!    - Scalar query over Record (`output == s.balance`)
//!    - Current `api::synthesize_seeded_spec_winner` failure when
//!      `types` are dropped.
//! 4. `irtext` round-trip (`morphic-ir/1`) vs `pcc::produce_bundle`
//!    failure on Record specs (missing `types` on `Bundle` and
//!    `module_functions`).
//! 5. Current `codegen::generate(..., "solidity")` and
//!    `assemble_user_contract` refusals on Record types, `FieldAccess`,
//!    and `RecordLit`.
//! 6. Two complete candidate stateful DeFi contract exhibits
//!    (`SimpleVault` and `Escrow`) run end-to-end through parse →
//!    typeck → `SynthesisEngine::with_module_spec` → `Verifier::with_module`
//!    → `eval::run_spec_tests_in`.
//! 7. Live `solc@0.8.28` + `@ethereumjs/evm@3.1.1` stateful storage
//!    capability probe (constructor args, storage persistence across
//!    sequential calls, atomic rollback on `require(...)` revert,
//!    `view` getter with 0 warnings).
//! 8. Standing budgets & dependency counts on `v1.8.0` (`Cargo.toml`
//!    deps, `packages/bundles/` bytes, `src/codegen/solidity.rs` lines).

#![cfg(not(feature = "wasm-playground"))]

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

use morphic::api;
use morphic::codegen;
use morphic::codegen::bindings::{BindingInput, CrownRoute};
use morphic::codegen::solidity;
use morphic::pcc;
use morphic::spec::ast::{FunctionSpec, TypeKind, TypeRef};
use morphic::spec::{parser, typeck};
use morphic::synthesis::engine::{
    CandidateImplementation, IRBinOp, IRLiteral, IRNode, Provenance, ScoreBreakdown, SpecIndex,
    SynthesisEngine,
};
use morphic::synthesis::{eval, irtext, selector};
use morphic::verify::verifier::{VerificationStatus, Verifier};

fn crown_serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn dummy_candidate(spec: FunctionSpec, body: IRNode) -> CandidateImplementation {
    CandidateImplementation {
        id: 172,
        body,
        spec_name: spec.name.clone(),
        spec,
        score: 0.0,
        scores: ScoreBreakdown {
            test_pass_ratio: 0.0,
            constraint_score: 0.0,
            complexity_score: 0.0,
            quality_score: 0.0,
            synthesis_time_us: 0,
        },
        generation: 0,
        provenance: Provenance::HumanGuided,
        verified: false,
        verification_status: None,
    }
}

/// Candidate stateful DeFi contract exhibit #1: `SimpleVault`.
/// Every function is pure Morphic using existing `LANGUAGE_REFERENCE.md` syntax.
const SIMPLE_VAULT_SRC: &str = r#"SimpleVault {
type VaultState = {
    balance: Int,
    total_deposits: Int,
    total_withdrawn: Int,
    paused: Bool
}

spec invariant {
    doc: "Vault accounting invariant: non-negative counters and balance conservation."
    input: s: VaultState
    output: Bool
    constraint: output == (s.balance >= 0 && s.total_deposits >= 0 && s.total_withdrawn >= 0 && s.balance == s.total_deposits - s.total_withdrawn)
    test "zero valid" { input: VaultState { balance: 0, total_deposits: 0, total_withdrawn: 0, paused: false } expect: true }
    test "funded valid" { input: VaultState { balance: 70, total_deposits: 100, total_withdrawn: 30, paused: false } expect: true }
    test "broken conservation" { input: VaultState { balance: 50, total_deposits: 100, total_withdrawn: 30, paused: false } expect: false }
}

spec init {
    doc: "Initialize vault with an initial non-negative deposit."
    input: initial_deposit: Int
    output: VaultState
    require: initial_deposit >= 0
    constraint: output == VaultState { balance: initial_deposit, total_deposits: initial_deposit, total_withdrawn: 0, paused: false }
    ensure: output.balance >= 0
    ensure: output.balance == output.total_deposits - output.total_withdrawn
    test "empty vault" { input: 0 expect: VaultState { balance: 0, total_deposits: 0, total_withdrawn: 0, paused: false } }
    test "seeded vault" { input: 1000 expect: VaultState { balance: 1000, total_deposits: 1000, total_withdrawn: 0, paused: false } }
}

spec deposit {
    doc: "Deposit positive amount into an unpaused vault, preserving balance conservation."
    input: s: VaultState, amount: Int
    output: VaultState
    require: s.balance >= 0
    require: s.total_deposits >= 0
    require: s.total_withdrawn >= 0
    require: s.balance == s.total_deposits - s.total_withdrawn
    require: !s.paused
    require: amount > 0
    constraint: output == VaultState { balance: s.balance + amount, total_deposits: s.total_deposits + amount, total_withdrawn: s.total_withdrawn, paused: s.paused }
    ensure: output.balance >= 0
    ensure: output.balance == output.total_deposits - output.total_withdrawn
    test "deposit 250" {
        input: (VaultState { balance: 100, total_deposits: 100, total_withdrawn: 0, paused: false }, 250)
        expect: VaultState { balance: 350, total_deposits: 350, total_withdrawn: 0, paused: false }
    }
}

spec withdraw {
    doc: "Withdraw positive amount within balance from an unpaused vault."
    input: s: VaultState, amount: Int
    output: VaultState
    require: s.balance >= 0
    require: s.total_deposits >= 0
    require: s.total_withdrawn >= 0
    require: s.balance == s.total_deposits - s.total_withdrawn
    require: !s.paused
    require: amount > 0
    require: amount <= s.balance
    constraint: output == VaultState { balance: s.balance - amount, total_deposits: s.total_deposits, total_withdrawn: s.total_withdrawn + amount, paused: s.paused }
    ensure: output.balance >= 0
    ensure: output.balance == output.total_deposits - output.total_withdrawn
    test "withdraw 40" {
        input: (VaultState { balance: 100, total_deposits: 100, total_withdrawn: 0, paused: false }, 40)
        expect: VaultState { balance: 60, total_deposits: 100, total_withdrawn: 40, paused: false }
    }
    test "full drain" {
        input: (VaultState { balance: 60, total_deposits: 100, total_withdrawn: 40, paused: false }, 60)
        expect: VaultState { balance: 0, total_deposits: 100, total_withdrawn: 100, paused: false }
    }
}

spec set_paused {
    doc: "Pause or unpause the vault without altering balances."
    input: s: VaultState, next_paused: Bool
    output: VaultState
    require: s.balance >= 0
    require: s.total_deposits >= 0
    require: s.total_withdrawn >= 0
    require: s.balance == s.total_deposits - s.total_withdrawn
    constraint: output == VaultState { balance: s.balance, total_deposits: s.total_deposits, total_withdrawn: s.total_withdrawn, paused: next_paused }
    ensure: output.balance == output.total_deposits - output.total_withdrawn
    test "pause" {
        input: (VaultState { balance: 60, total_deposits: 100, total_withdrawn: 40, paused: false }, true)
        expect: VaultState { balance: 60, total_deposits: 100, total_withdrawn: 40, paused: true }
    }
}

spec available {
    doc: "View available withdrawable balance (0 when paused)."
    input: s: VaultState
    output: Int
    require: s.balance >= 0
    constraint: s.paused == true || output == s.balance
    constraint: s.paused != true || output == 0
    test "active" { input: VaultState { balance: 60, total_deposits: 100, total_withdrawn: 40, paused: false } expect: 60 }
    test "paused" { input: VaultState { balance: 60, total_deposits: 100, total_withdrawn: 40, paused: true } expect: 0 }
}
}"#;

/// Candidate stateful DeFi contract exhibit #2: `Escrow`.
const ESCROW_SRC: &str = r#"Escrow {
type EscrowState = {
    amount: Int,
    funded: Bool,
    released: Bool,
    refunded: Bool
}

spec init {
    doc: "Create an unfunded escrow for a strictly positive target amount."
    input: target_amount: Int
    output: EscrowState
    require: target_amount > 0
    constraint: output == EscrowState { amount: target_amount, funded: false, released: false, refunded: false }
    ensure: output.amount > 0
    ensure: !(output.released && output.refunded)
    test "init 500" { input: 500 expect: EscrowState { amount: 500, funded: false, released: false, refunded: false } }
}

spec fund {
    doc: "Mark escrow as funded once before any settlement."
    input: s: EscrowState
    output: EscrowState
    require: s.amount > 0
    require: !s.funded
    require: !s.released
    require: !s.refunded
    constraint: output == EscrowState { amount: s.amount, funded: true, released: false, refunded: false }
    ensure: output.funded
    ensure: !(output.released && output.refunded)
    test "fund" {
        input: EscrowState { amount: 500, funded: false, released: false, refunded: false }
        expect: EscrowState { amount: 500, funded: true, released: false, refunded: false }
    }
}

spec release {
    doc: "Release funded escrow to beneficiary; mutually exclusive with refund."
    input: s: EscrowState
    output: EscrowState
    require: s.amount > 0
    require: s.funded
    require: !s.released
    require: !s.refunded
    constraint: output == EscrowState { amount: s.amount, funded: s.funded, released: true, refunded: false }
    ensure: output.released
    ensure: !(output.released && output.refunded)
    test "release" {
        input: EscrowState { amount: 500, funded: true, released: false, refunded: false }
        expect: EscrowState { amount: 500, funded: true, released: true, refunded: false }
    }
}

spec refund {
    doc: "Refund funded escrow to depositor; mutually exclusive with release."
    input: s: EscrowState
    output: EscrowState
    require: s.amount > 0
    require: s.funded
    require: !s.released
    require: !s.refunded
    constraint: output == EscrowState { amount: s.amount, funded: s.funded, released: false, refunded: true }
    ensure: output.refunded
    ensure: !(output.released && output.refunded)
    test "refund" {
        input: EscrowState { amount: 500, funded: true, released: false, refunded: false }
        expect: EscrowState { amount: 500, funded: true, released: false, refunded: true }
    }
}

spec is_settled {
    doc: "True once the escrow has been released or refunded."
    input: s: EscrowState
    output: Bool
    constraint: output == (s.released || s.refunded)
    test "open" { input: EscrowState { amount: 500, funded: true, released: false, refunded: false } expect: false }
    test "released" { input: EscrowState { amount: 500, funded: true, released: true, refunded: false } expect: true }
    test "refunded" { input: EscrowState { amount: 500, funded: true, released: false, refunded: true } expect: true }
}
}"#;

// ── 1. Multi-spec Record parse, typeck & eval ────────────

#[test]
fn p172_record_module_parse_typeck_and_eval() {
    let parsed = parser::parse(SIMPLE_VAULT_SRC).expect("SimpleVault parses");
    assert_eq!(parsed.name, "SimpleVault");
    assert_eq!(parsed.types.len(), 1);
    assert_eq!(parsed.functions.len(), 6);
    let checked = typeck::check(parsed).expect("SimpleVault typechecks");

    let fields = match &checked.spec.types[0].kind {
        TypeKind::Record { fields } => fields.len(),
        other => panic!("expected Record, got {other:?}"),
    };
    assert_eq!(fields, 4);

    let index = SpecIndex::from_module(&checked.spec);
    let deposit_spec = checked
        .spec
        .functions
        .iter()
        .find(|f| f.name == "deposit")
        .unwrap();
    let deposit_body = IRNode::RecordLit {
        type_name: "VaultState".into(),
        fields: vec![
            (
                "balance".into(),
                IRNode::BinOp(
                    IRBinOp::Add,
                    Box::new(IRNode::FieldAccess {
                        base: Box::new(IRNode::Var("s".into())),
                        field: "balance".into(),
                    }),
                    Box::new(IRNode::Var("amount".into())),
                ),
            ),
            (
                "total_deposits".into(),
                IRNode::BinOp(
                    IRBinOp::Add,
                    Box::new(IRNode::FieldAccess {
                        base: Box::new(IRNode::Var("s".into())),
                        field: "total_deposits".into(),
                    }),
                    Box::new(IRNode::Var("amount".into())),
                ),
            ),
            (
                "total_withdrawn".into(),
                IRNode::FieldAccess {
                    base: Box::new(IRNode::Var("s".into())),
                    field: "total_withdrawn".into(),
                },
            ),
            (
                "paused".into(),
                IRNode::FieldAccess {
                    base: Box::new(IRNode::Var("s".into())),
                    field: "paused".into(),
                },
            ),
        ],
    };
    let run = eval::run_spec_tests_in(&deposit_body, deposit_spec, &index);
    assert_eq!(run.evaluable, 1);
    assert_eq!(run.passed, 1);

    // Also measure nested record + list-field parse & typeck.
    let nested_src = r#"NestedProbe {
type Inner = { a: Int, flag: Bool }
type Outer = { inner: Inner, items: List<Int>, label: String }
spec get_a {
    input: o: Outer
    output: Int
    constraint: output == o.inner.a
    test "nested" { input: Outer { inner: Inner { a: 7, flag: true }, items: [1, 2], label: "ok" } expect: 7 }
}
}"#;
    let nested_checked = typeck::check(parser::parse(nested_src).expect("nested parses"))
        .expect("nested typechecks");
    let nested_idx = SpecIndex::from_module(&nested_checked.spec);
    let get_a_body = IRNode::FieldAccess {
        base: Box::new(IRNode::FieldAccess {
            base: Box::new(IRNode::Var("o".into())),
            field: "inner".into(),
        }),
        field: "a".into(),
    };
    let nested_run = eval::run_spec_tests_in(&get_a_body, &nested_checked.spec.functions[0], &nested_idx);
    assert_eq!(nested_run.evaluable, 1);
    assert_eq!(nested_run.passed, 1);

    println!(
        "P172|parse-typeck-eval|SimpleVault types={} funcs={} deposit_eval={}/{} nested_eval={}/{}",
        checked.spec.types.len(),
        checked.spec.functions.len(),
        run.passed,
        run.evaluable,
        nested_run.passed,
        nested_run.evaluable
    );
}

// ── 2. Z3 verification WITH vs WITHOUT module types + invariant helper call ──

#[cfg(feature = "z3-support")]
#[test]
fn p172_z3_with_vs_without_module_types_and_helper_invariant() {
    let _guard = crown_serial();

    let checked = typeck::check(parser::parse(SIMPLE_VAULT_SRC).unwrap()).unwrap();
    let deposit_spec = checked
        .spec
        .functions
        .iter()
        .find(|f| f.name == "deposit")
        .unwrap();
    let deposit_body = IRNode::RecordLit {
        type_name: "VaultState".into(),
        fields: vec![
            (
                "balance".into(),
                IRNode::BinOp(
                    IRBinOp::Add,
                    Box::new(IRNode::FieldAccess {
                        base: Box::new(IRNode::Var("s".into())),
                        field: "balance".into(),
                    }),
                    Box::new(IRNode::Var("amount".into())),
                ),
            ),
            (
                "total_deposits".into(),
                IRNode::BinOp(
                    IRBinOp::Add,
                    Box::new(IRNode::FieldAccess {
                        base: Box::new(IRNode::Var("s".into())),
                        field: "total_deposits".into(),
                    }),
                    Box::new(IRNode::Var("amount".into())),
                ),
            ),
            (
                "total_withdrawn".into(),
                IRNode::FieldAccess {
                    base: Box::new(IRNode::Var("s".into())),
                    field: "total_withdrawn".into(),
                },
            ),
            (
                "paused".into(),
                IRNode::FieldAccess {
                    base: Box::new(IRNode::Var("s".into())),
                    field: "paused".into(),
                },
            ),
        ],
    };

    let cand = dummy_candidate(deposit_spec.clone(), deposit_body.clone());

    // (a) Verifier::with_module(&checked.spec) -> Tier-1 Verified!
    let with_mod = Verifier::with_module(&checked.spec).verify_one(&cand, deposit_spec);
    assert_eq!(with_mod.status, VerificationStatus::Verified);

    // (b) Verifier::with_specs(functions) (dropping types, like current api/main) -> Inconclusive!
    let without_types =
        Verifier::with_specs(&checked.spec.functions).verify_one(&cand, deposit_spec);
    assert_eq!(without_types.status, VerificationStatus::Inconclusive);

    // (c) Measure whether Z3 inlines a module-level `invariant(s)` helper inside require:/ensure:.
    let helper_inv_src = r#"HelperInv {
type VaultState = { balance: Int, total_deposits: Int, total_withdrawn: Int, paused: Bool }
spec invariant {
    input: s: VaultState
    output: Bool
    constraint: output == (s.balance >= 0 && s.total_deposits >= 0 && s.total_withdrawn >= 0 && s.balance == s.total_deposits - s.total_withdrawn)
}
spec deposit_via_inv {
    input: s: VaultState, amount: Int
    output: VaultState
    require: invariant(s)
    require: !s.paused
    require: amount > 0
    constraint: output == VaultState { balance: s.balance + amount, total_deposits: s.total_deposits + amount, total_withdrawn: s.total_withdrawn, paused: s.paused }
    ensure: invariant(output)
}
}"#;
    let inv_checked = typeck::check(parser::parse(helper_inv_src).unwrap()).unwrap();
    let dep_inv_spec = inv_checked
        .spec
        .functions
        .iter()
        .find(|f| f.name == "deposit_via_inv")
        .unwrap();
    let dep_inv_cand = dummy_candidate(dep_inv_spec.clone(), deposit_body);
    let helper_res = Verifier::with_module(&inv_checked.spec).verify_one(&dep_inv_cand, dep_inv_spec);

    // (d) Same helper invariant written as `invariant(s) == true` (Expr::Call inside BinOp::Eq).
    let helper_inv_eq_src = r#"HelperInvEq {
type VaultState = { balance: Int, total_deposits: Int, total_withdrawn: Int, paused: Bool }
spec invariant {
    input: s: VaultState
    output: Bool
    constraint: output == (s.balance >= 0 && s.total_deposits >= 0 && s.total_withdrawn >= 0 && s.balance == s.total_deposits - s.total_withdrawn)
}
spec deposit_via_inv_eq {
    input: s: VaultState, amount: Int
    output: VaultState
    require: invariant(s) == true
    require: !s.paused
    require: amount > 0
    constraint: output == VaultState { balance: s.balance + amount, total_deposits: s.total_deposits + amount, total_withdrawn: s.total_withdrawn, paused: s.paused }
    ensure: invariant(output) == true
}
}"#;
    let inv_eq_checked = typeck::check(parser::parse(helper_inv_eq_src).unwrap()).unwrap();
    let dep_inv_eq_spec = inv_eq_checked
        .spec
        .functions
        .iter()
        .find(|f| f.name == "deposit_via_inv_eq")
        .unwrap();
    let dep_inv_eq_cand = dummy_candidate(dep_inv_eq_spec.clone(), dep_inv_cand.body.clone());
    let helper_eq_res =
        Verifier::with_module(&inv_eq_checked.spec).verify_one(&dep_inv_eq_cand, dep_inv_eq_spec);

    println!(
        "P172|z3-types|with_module={:?} without_types={:?} helper_bare={:?} helper_eq_true={:?} req0_ast={:?}",
        with_mod.status,
        without_types.status,
        helper_res.status,
        helper_eq_res.status,
        dep_inv_spec.preconditions[0]
    );
}

// ── 3. Synthesis seeding boundaries on Record specs ──────

#[test]
fn p172_record_synthesis_seeding_boundaries() {
    let _guard = crown_serial();

    let run_with_module = |src: &str, fn_name: &str| -> (String, usize, usize, String) {
        let checked = typeck::check(parser::parse(src).unwrap()).unwrap();
        let spec = checked
            .spec
            .functions
            .iter()
            .find(|f| f.name == fn_name)
            .unwrap()
            .clone();
        let cfg = api::playground_config();
        let mut engine = SynthesisEngine::with_module_spec(cfg, &checked.spec);
        let cands = engine.run(&spec).unwrap_or_default();
        let verified = Verifier::with_module(&checked.spec)
            .verify_all(cands, &spec)
            .unwrap_or_default();
        let index = SpecIndex::from_module(&checked.spec);
        if let Ok(winner) = selector::select_best(verified, &spec) {
            let run = eval::run_spec_tests_in(&winner.body, &spec, &index);
            let status = winner
                .verification_status
                .as_ref()
                .map(|s| format!("{:?}", s))
                .unwrap_or_else(|| "None".into());
            (status, run.passed, run.evaluable, format!("{:?}", winner.provenance))
        } else {
            ("NoWinner".into(), 0, spec.tests.len(), "None".into())
        }
    };

    // Case A: whole-record equation + extra invariant ensures (`deposit` in SimpleVault)
    let case_a = run_with_module(SIMPLE_VAULT_SRC, "deposit");

    // Case B: complementary 2-branch guarded whole-record equation (2 rows, comparison complements)
    let case_b_src = r#"GuardedRec {
type Counter = { value: Int, capped: Bool }
spec add_capped {
    input: s: Counter, delta: Int, cap: Int
    output: Counter
    require: s.value >= 0
    require: delta >= 0
    require: cap >= 0
    constraint: s.value + delta > cap || output == Counter { value: s.value + delta, capped: false }
    constraint: s.value + delta <= cap || output == Counter { value: cap, capped: true }
    test "under" { input: (Counter { value: 10, capped: false }, 5, 20) expect: Counter { value: 15, capped: false } }
    test "over" { input: (Counter { value: 10, capped: false }, 15, 20) expect: Counter { value: 20, capped: true } }
}
}"#;
    let case_b = run_with_module(case_b_src, "add_capped");

    // Case B2: same complementary guard WITH a 3rd invariant postcondition (measures `len() != 2` cap)
    let case_b2_src = r#"GuardedRecPlusInv {
type Counter = { value: Int, capped: Bool }
spec add_capped_inv {
    input: s: Counter, delta: Int, cap: Int
    output: Counter
    require: s.value >= 0
    require: delta >= 0
    require: cap >= 0
    constraint: s.value + delta > cap || output == Counter { value: s.value + delta, capped: false }
    constraint: s.value + delta <= cap || output == Counter { value: cap, capped: true }
    ensure: output.value <= cap
    test "under" { input: (Counter { value: 10, capped: false }, 5, 20) expect: Counter { value: 15, capped: false } }
    test "over" { input: (Counter { value: 10, capped: false }, 15, 20) expect: Counter { value: 20, capped: true } }
}
}"#;
    let case_b2 = run_with_module(case_b2_src, "add_capped_inv");

    // Case C: unconditional fieldwise-only equations (no whole-record literal, no guard rows)
    let case_c_src = r#"FieldwiseOnly {
type Pair = { a: Int, b: Int }
spec bump_a {
    input: s: Pair, d: Int
    output: Pair
    ensure: output.a == s.a + d
    ensure: output.b == s.b
    test "bump" { input: (Pair { a: 3, b: 9 }, 4) expect: Pair { a: 7, b: 9 } }
}
}"#;
    let case_c = run_with_module(case_c_src, "bump_a");

    // Case D: fieldwise equations + extra invariant ensure
    let case_d_src = r#"FieldwiseInv {
type Pair = { a: Int, b: Int }
spec bump_pos {
    input: s: Pair, d: Int
    output: Pair
    require: s.a >= 0
    require: d >= 0
    ensure: output.a == s.a + d
    ensure: output.b == s.b
    ensure: output.a >= 0
    test "bump" { input: (Pair { a: 3, b: 9 }, 4) expect: Pair { a: 7, b: 9 } }
}
}"#;
    let case_d = run_with_module(case_d_src, "bump_pos");

    // Case E: guarded scalar query over record (`available` in SimpleVault)
    let case_e = run_with_module(SIMPLE_VAULT_SRC, "available");

    // Case F: current `api::synthesize_seeded_spec_winner` (drops `checked.spec.types`!)
    let case_f = match api::synthesize_seeded_spec_winner(SIMPLE_VAULT_SRC, "deposit", 42) {
        Ok((rep, _)) => format!(
            "ok(status={},battery={}/{})",
            rep.winner.verification_status, rep.winner.tests_passed, rep.winner.tests_total
        ),
        Err(e) => format!("err({:?})", e),
    };

    println!("P172|synth|case_a_whole_rec_plus_inv={case_a:?}");
    println!("P172|synth|case_b_guarded_whole_rec_2rows={case_b:?}");
    println!("P172|synth|case_b2_guarded_whole_rec_3rows={case_b2:?}");
    println!("P172|synth|case_c_fieldwise_only={case_c:?}");
    println!("P172|synth|case_d_fieldwise_plus_inv={case_d:?}");
    println!("P172|synth|case_e_guarded_scalar_query={case_e:?}");
    println!("P172|synth|case_f_current_api_drops_types={case_f}");

    // Case A, B, and E already work with SynthesisEngine::with_module_spec!
    assert_eq!(case_a.1, 1, "Case A battery passes");
    assert_eq!(case_b.1, 2, "Case B battery passes");
    assert_eq!(case_e.1, 2, "Case E battery passes");
    if cfg!(feature = "z3-support") {
        assert_eq!(case_a.0, "Verified", "Case A verifies Tier-1");
        assert_eq!(case_b.0, "Verified", "Case B verifies Tier-1");
        assert_eq!(case_e.0, "Verified", "Case E verifies Tier-1");
    }
}

// ── 4. irtext round-trip vs PCC Bundle boundary ──────────

#[test]
fn p172_pcc_and_irtext_record_boundary() {
    let _guard = crown_serial();

    let checked = typeck::check(parser::parse(SIMPLE_VAULT_SRC).unwrap()).unwrap();
    let deposit_spec = checked
        .spec
        .functions
        .iter()
        .find(|f| f.name == "deposit")
        .unwrap()
        .clone();

    let body = IRNode::RecordLit {
        type_name: "VaultState".into(),
        fields: vec![
            (
                "balance".into(),
                IRNode::BinOp(
                    IRBinOp::Add,
                    Box::new(IRNode::FieldAccess {
                        base: Box::new(IRNode::Var("s".into())),
                        field: "balance".into(),
                    }),
                    Box::new(IRNode::Var("amount".into())),
                ),
            ),
            (
                "total_deposits".into(),
                IRNode::BinOp(
                    IRBinOp::Add,
                    Box::new(IRNode::FieldAccess {
                        base: Box::new(IRNode::Var("s".into())),
                        field: "total_deposits".into(),
                    }),
                    Box::new(IRNode::Var("amount".into())),
                ),
            ),
            (
                "total_withdrawn".into(),
                IRNode::FieldAccess {
                    base: Box::new(IRNode::Var("s".into())),
                    field: "total_withdrawn".into(),
                },
            ),
            (
                "paused".into(),
                IRNode::FieldAccess {
                    base: Box::new(IRNode::Var("s".into())),
                    field: "paused".into(),
                },
            ),
        ],
    };

    // (a) irtext already round-trips RecordLit + FieldAccess cleanly.
    let rendered = irtext::write_ir(&body);
    let reparsed = irtext::parse_ir(&rendered).expect("irtext parses RecordLit + FieldAccess");
    assert_eq!(rendered, irtext::write_ir(&reparsed));

    // (b) pcc::produce_bundle:
    // - Under `z3-support` (Tier-1), `pipeline_crown` wraps the spec in
    //   `Spec { types: Vec::new(), ... }` and runs `typeck::check`, failing
    //   with "Record literal names undeclared type 'VaultState'".
    // - Under `no-z3` (Tier-2), `reproduce` skips `typeck::check` and runs
    //   dynamic `eval` alone, producing a bundle that still lacks `types`
    //   (and a Tier-1 claim is refused as `unexamined`).
    let input = BindingInput {
        spec: deposit_spec,
        body,
        tier: if cfg!(feature = "z3-support") {
            "tier-1".into()
        } else {
            "tier-2".into()
        },
        verdict_basis: if cfg!(feature = "z3-support") {
            "z3-verified".into()
        } else {
            "executed-exact".into()
        },
        battery_pinned: 1,
        battery_silent: 0,
        crown_route: CrownRoute::Pipeline,
    };
    // (b) pcc::produce_bundle (passing empty types) refuses Record specs
    // by name in BOTH Z3 and no-Z3 builds since Phase 173 (IKONIK_19_SCOPE §3),
    // while `pcc::produce_bundle_with_types(&input, &checked.spec.types)`
    // succeeds cleanly (covered in `tests/phase173_types_and_pcc.rs`).
    let pcc_err = pcc::produce_bundle(&input)
        .expect_err("type-less pcc::produce_bundle refuses Record spec by name");
    assert!(
        pcc_err.contains("undeclared type 'VaultState'"),
        "unexpected pcc_err: {pcc_err}"
    );
    println!(
        "P172|pcc-boundary|bundle_version={} irtext_roundtrip=ok irtext_bytes={} produce_bundle_err=\"{}\"",
        pcc::BUNDLE_VERSION,
        rendered.len(),
        pcc_err
    );
}

// ── 5. Current Solidity emitter refusals on Records ──────

#[test]
fn p172_solidity_emitter_current_record_refusals() {
    let _guard = crown_serial();

    let checked = typeck::check(parser::parse(SIMPLE_VAULT_SRC).unwrap()).unwrap();
    let deposit_spec = checked
        .spec
        .functions
        .iter()
        .find(|f| f.name == "deposit")
        .unwrap()
        .clone();
    let cand = dummy_candidate(
        deposit_spec,
        IRNode::RecordLit {
            type_name: "VaultState".into(),
            fields: vec![
                ("balance".into(), IRNode::Literal(IRLiteral::Int(0))),
                ("total_deposits".into(), IRNode::Literal(IRLiteral::Int(0))),
                ("total_withdrawn".into(), IRNode::Literal(IRLiteral::Int(0))),
                ("paused".into(), IRNode::Literal(IRLiteral::Bool(false))),
            ],
        },
    );

    // Type-less `codegen::generate(..., "solidity")` continues to refuse
    // undeclared `Named` types by name (preserving 1.8 pins).
    let single_err = codegen::generate(&cand, "solidity")
        .expect_err("type-less solidity emitter refuses undeclared TypeRef::Named");

    // Retired in place at Phase 174 (IKONIK_19_SCOPE §4): `assemble_user_contract`
    // now supports pure-record modules (`struct VaultState` + `public pure`).
    let assembled = solidity::assemble_user_contract(SIMPLE_VAULT_SRC, 42)
        .expect("Phase 174 wired Record -> struct in assemble_user_contract");
    assert!(assembled.contract_source.contains("struct VaultState {"));

    println!(
        "P172|solidity-refusal|single=\"{}\" assemble=retired_at_174(bytes={})",
        single_err,
        assembled.contract_source.len()
    );
}

// ── 6. Two complete candidate stateful DeFi exhibits ─────

#[test]
fn p172_stateful_exhibits_end_to_end_synthesis_and_z3() {
    let _guard = crown_serial();

    for (label, src) in [("SimpleVault", SIMPLE_VAULT_SRC), ("Escrow", ESCROW_SRC)] {
        let checked = typeck::check(parser::parse(src).expect("exhibit parses"))
            .expect("exhibit typechecks");
        let index = SpecIndex::from_module(&checked.spec);
        for spec in &checked.spec.functions {
            let cfg = api::playground_config();
            let mut engine = SynthesisEngine::with_module_spec(cfg, &checked.spec);
            let cands = engine.run(spec).expect("engine runs");
            let verified = Verifier::with_module(&checked.spec)
                .verify_all(cands, spec)
                .expect("verify_all runs");
            let winner = selector::select_best(verified, spec)
                .unwrap_or_else(|e| panic!("{label}::{} produced no winner: {e:?}", spec.name));
            let run = eval::run_spec_tests_in(&winner.body, spec, &index);
            let status = winner
                .verification_status
                .as_ref()
                .map(|s| format!("{:?}", s))
                .unwrap_or_else(|| "None".into());

            assert_eq!(
                run.passed, run.evaluable,
                "{label}::{}: all evaluable tests must pass",
                spec.name
            );
            assert_eq!(
                run.evaluable,
                spec.tests.len(),
                "{label}::{}: all tests must be evaluable",
                spec.name
            );
            if cfg!(feature = "z3-support") {
                assert_eq!(
                    winner.verification_status,
                    Some(VerificationStatus::Verified),
                    "{label}::{} must verify at Tier-1 under Z3",
                    spec.name
                );
            }

            let is_state_param0 = spec
                .params
                .first()
                .map(|p| matches!(&p.ty, TypeRef::Named(n) if n == &checked.spec.types[0].name))
                .unwrap_or(false);
            let returns_state =
                matches!(&spec.return_type, TypeRef::Named(n) if n == &checked.spec.types[0].name);
            let role = if spec.name == "init" && returns_state {
                "constructor"
            } else if is_state_param0 && returns_state {
                "transition"
            } else if is_state_param0 && !returns_state {
                "view"
            } else {
                "pure"
            };

            println!(
                "P172|exhibit|{label}::{} role={role} status={status} battery={}/{}/{} requires={} ensures={}",
                spec.name,
                run.passed,
                run.evaluable,
                spec.tests.len(),
                spec.preconditions.len(),
                spec.postconditions.len()
            );
        }
    }
}

// ── 7. Live solc@0.8.28 + @ethereumjs/evm stateful probe ─

#[test]
fn p172_evm_stateful_storage_and_rollback_probe() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let harness_dir = manifest_dir.join("target").join("solidity-harness");
    if !harness_dir.join("node_modules").join("solc").exists() {
        println!("P172|evm-stateful|skipped_uninstalled (run phase170_evm_harness first)");
        return;
    }

    // Minimal stateful contract matching our proposed generated shape:
    // struct + private storage `_state` + constructor + `internal pure` core +
    // mutating `public` transition wrapper + `public view` query wrapper.
    let probe_js = r#"
const path = require('path');
const nm = path.resolve(process.argv[1], 'node_modules');
const solc = require(path.join(nm, 'solc'));
const { EVM } = require(path.join(nm, '@ethereumjs', 'evm'));
const { ethers } = require(path.join(nm, 'ethers'));

const src = `// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

contract ProbeVault {
    struct VaultState {
        int256 balance;
        int256 total_deposits;
        int256 total_withdrawn;
        bool paused;
    }

    VaultState private _state;

    constructor(int256 initial_deposit) {
        _state = _morphic_init(initial_deposit);
    }

    function state() public view returns (VaultState memory) {
        return _state;
    }

    function deposit(int256 amount) public returns (VaultState memory) {
        VaultState memory next = _morphic_deposit(_state, amount);
        _state = next;
        return next;
    }

    function withdraw(int256 amount) public returns (VaultState memory) {
        VaultState memory next = _morphic_withdraw(_state, amount);
        _state = next;
        return next;
    }

    function available() public view returns (int256) {
        return _morphic_available(_state);
    }

    function _morphic_init(int256 initial_deposit) internal pure returns (VaultState memory) {
        require((initial_deposit >= 0), "Precondition violated");
        return VaultState({ balance: initial_deposit, total_deposits: initial_deposit, total_withdrawn: 0, paused: false });
    }

    function _morphic_deposit(VaultState memory s, int256 amount) internal pure returns (VaultState memory) {
        require((s.balance >= 0), "Precondition violated");
        require((!(s.paused)), "Precondition violated");
        require((amount > 0), "Precondition violated");
        return VaultState({ balance: (s.balance + amount), total_deposits: (s.total_deposits + amount), total_withdrawn: s.total_withdrawn, paused: s.paused });
    }

    function _morphic_withdraw(VaultState memory s, int256 amount) internal pure returns (VaultState memory) {
        require((s.balance >= 0), "Precondition violated");
        require((!(s.paused)), "Precondition violated");
        require((amount > 0), "Precondition violated");
        require((amount <= s.balance), "Precondition violated");
        return VaultState({ balance: (s.balance - amount), total_deposits: s.total_deposits, total_withdrawn: (s.total_withdrawn + amount), paused: s.paused });
    }

    function _morphic_available(VaultState memory s) internal pure returns (int256) {
        require((s.balance >= 0), "Precondition violated");
        return (s.paused ? int256(0) : s.balance);
    }
}
`;

(async () => {
  const input = {
    language: 'Solidity',
    sources: { 'ProbeVault.sol': { content: src } },
    settings: {
      evmVersion: 'shanghai',
      optimizer: { enabled: false },
      outputSelection: { '*': { '*': ['abi', 'evm.bytecode.object'] } }
    }
  };
  const out = JSON.parse(solc.compile(JSON.stringify(input)));
  const diags = out.errors || [];
  if (diags.length !== 0) throw new Error('solc diagnostics: ' + JSON.stringify(diags));
  const compiled = out.contracts['ProbeVault.sol']['ProbeVault'];
  const iface = new ethers.Interface(compiled.abi);
  const evm = await EVM.create();

  // 1. Failing constructor (initial_deposit = -1) must revert
  const badCtor = ethers.concat(['0x' + compiled.evm.bytecode.object, iface.encodeDeploy([-1n])]);
  const badDeploy = await evm.runCall({ data: ethers.getBytes(badCtor), gasLimit: 30_000_000n });
  if (!badDeploy.execResult.exceptionError) throw new Error('bad constructor did not revert');

  // 2. Valid constructor (initial_deposit = 100)
  const okCtor = ethers.concat(['0x' + compiled.evm.bytecode.object, iface.encodeDeploy([100n])]);
  const deploy = await evm.runCall({ data: ethers.getBytes(okCtor), gasLimit: 30_000_000n });
  if (deploy.execResult.exceptionError || !deploy.createdAddress) throw new Error('deploy failed');
  const addr = deploy.createdAddress;

  // 3. deposit(250) -> balance = 350
  const r1 = await evm.runCall({ to: addr, data: ethers.getBytes(iface.encodeFunctionData('deposit', [250n])), gasLimit: 30_000_000n });
  if (r1.execResult.exceptionError) throw new Error('deposit failed');

  // 4. Reverting withdraw(999) -> must revert AND preserve balance == 350
  const r2 = await evm.runCall({ to: addr, data: ethers.getBytes(iface.encodeFunctionData('withdraw', [999n])), gasLimit: 30_000_000n });
  if (!r2.execResult.exceptionError) throw new Error('overdraw did not revert');

  // 5. view available() -> must still be 350 (proving persistence + atomic rollback)
  const r3 = await evm.runCall({ to: addr, data: ethers.getBytes(iface.encodeFunctionData('available', [])), gasLimit: 30_000_000n });
  const [avail] = iface.decodeFunctionResult('available', r3.execResult.returnValue);
  if (avail !== 350n) throw new Error('expected available=350, got ' + avail);

  // 6. view state() -> struct tuple [350, 350, 0, false]
  const r4 = await evm.runCall({ to: addr, data: ethers.getBytes(iface.encodeFunctionData('state', [])), gasLimit: 30_000_000n });
  const [st] = iface.decodeFunctionResult('state', r4.execResult.returnValue);
  console.log(`P172|evm-stateful|solc=${solc.version()} warnings=0 bad_ctor_reverted=true avail=${avail} state=[${st.balance},${st.total_deposits},${st.total_withdrawn},${st.paused}]`);
})().catch((e) => { console.error(e); process.exit(1); });
"#;

    let out = Command::new("node")
        .arg("-e")
        .arg(probe_js)
        .arg(&harness_dir)
        .output()
        .expect("node executes stateful EVM probe");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "stateful EVM probe failed:\nstdout: {stdout}\nstderr: {stderr}"
    );
    print!("{stdout}");
    assert!(stdout.contains("warnings=0"));
    assert!(stdout.contains("avail=350"));
    assert!(stdout.contains("state=[350,350,0,false]"));
}

// ── 8. Standing budgets & footprint snapshot on v1.8.0 ───

#[test]
fn p172_standing_budgets_and_footprint() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));

    let bundles_dir = manifest_dir.join(pcc::BUNDLES_DIR);
    let mut bundle_count = 0usize;
    let mut bundle_bytes = 0u64;
    for entry in std::fs::read_dir(&bundles_dir).expect("read packages/bundles") {
        let entry = entry.expect("dir entry");
        let meta = entry.metadata().expect("meta");
        if meta.is_file() {
            bundle_count += 1;
            bundle_bytes += meta.len();
        }
    }

    let sol_rs = std::fs::read_to_string(manifest_dir.join("src/codegen/solidity.rs"))
        .expect("read solidity.rs");
    let sol_lines = sol_rs.lines().count();

    println!(
        "P172|standing|bundles_files={bundle_count} bundles_bytes={bundle_bytes} solidity_rs_lines={sol_lines} bundle_version={}",
        pcc::BUNDLE_VERSION
    );
    assert_eq!(bundle_bytes, 267_156, "v1.8.0 standing packages/bundles bytes");
    assert_eq!(pcc::BUNDLE_VERSION, 1);
}
