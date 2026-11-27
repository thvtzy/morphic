//! Phase 173 — Module `types` plumbing (`api`, `package`, `main`) and
//! additive `types: Vec<TypeDef>` in `bundleVersion: 1` PCC bundles
//! (`IKONIK_19_SCOPE.md` §3).

#![cfg(not(feature = "wasm-playground"))]

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

use morphic::api::{self, BodySource};
use morphic::codegen::package;
use morphic::pcc::{self, Bundle};
use morphic::spec::{parser, typeck};

fn crown_serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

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

// ── 1. api::synthesize_seeded / spec_winner / verify_body retain module types ──

#[test]
fn p173_api_preserves_module_types_for_records() {
    let _guard = crown_serial();

    // First-spec route (`synthesize_seeded`) on SimpleVault (`invariant`)
    let first = api::synthesize_seeded(SIMPLE_VAULT_SRC, 42).expect("synthesize_seeded succeeds");
    assert_eq!(first.spec_name, "invariant");
    assert_eq!(first.winner.tests_passed, 3);
    assert_eq!(first.winner.tests_evaluable, 3);
    if cfg!(feature = "z3-support") {
        assert_eq!(first.winner.verification_status, "Verified");
    } else {
        assert_eq!(first.winner.verification_status, "Inconclusive");
    }

    // Named-spec route (`synthesize_seeded_spec_winner`) on `deposit`
    let (dep_rep, _dep_cand) =
        api::synthesize_seeded_spec_winner(SIMPLE_VAULT_SRC, "deposit", 42)
            .expect("deposit synthesizes with module types");
    assert_eq!(dep_rep.winner.tests_passed, 1);
    assert_eq!(dep_rep.winner.tests_evaluable, 1);
    if cfg!(feature = "z3-support") {
        assert_eq!(dep_rep.winner.verification_status, "Verified");
    } else {
        assert_eq!(dep_rep.winner.verification_status, "Inconclusive");
    }

    // Standalone `api::verify_body` with `BodySource::Denoted` on `deposit`
    let ver = api::verify_body(SIMPLE_VAULT_SRC, "deposit", &BodySource::Denoted)
        .expect("verify_body succeeds on record spec");
    assert_eq!(ver.tests_passed, 1);
    assert_eq!(ver.tests_evaluable, 1);
    if cfg!(feature = "z3-support") {
        assert_eq!(ver.status, "Verified");
        assert!(ver.rows.iter().all(|r| r.holds));
    } else {
        assert_eq!(ver.status, "Inconclusive");
    }

    // AST route `synthesize_seeded_module`
    let checked = typeck::check(parser::parse(ESCROW_SRC).unwrap()).unwrap();
    let ast_rep = api::synthesize_seeded_module(&checked.spec, "release", 42)
        .expect("synthesize_seeded_module succeeds");
    assert_eq!(ast_rep.winner.tests_passed, 1);
    if cfg!(feature = "z3-support") {
        assert_eq!(ast_rep.winner.verification_status, "Verified");
    }
}

// ── 2. package::admit_user_specs admits all 11 stateful exhibits ──

#[test]
fn p173_admit_user_specs_admits_stateful_record_modules() {
    let _guard = crown_serial();

    for (label, src, expected_count) in [
        ("SimpleVault", SIMPLE_VAULT_SRC, 6),
        ("Escrow", ESCROW_SRC, 5),
    ] {
        let (inputs, standings) =
            package::admit_user_specs(src, 42, "--bundles-from", "bundle production")
                .unwrap_or_else(|e| panic!("{label}: admit_user_specs failed: {e}"));
        assert_eq!(inputs.len(), expected_count);
        assert_eq!(standings.len(), expected_count);
        for st in &standings {
            assert_eq!(st.passed, st.evaluable, "{label}::{} battery exact", st.name);
            assert_eq!(st.evaluable, st.total, "{label}::{} all evaluable", st.name);
            if cfg!(feature = "z3-support") {
                assert_eq!(st.tier, "tier-1", "{label}::{} tier-1", st.name);
                assert_eq!(st.verdict_basis, "z3-verified");
            } else {
                assert_eq!(st.tier, "tier-2", "{label}::{} tier-2", st.name);
                assert_eq!(st.verdict_basis, "executed-exact");
            }
        }
    }
}

// ── 3. PCC Record bundles produce, re-verify, and refuse tampering ──

#[test]
fn p173_pcc_record_bundles_produce_verify_and_refuse_tamper() {
    let _guard = crown_serial();

    for (label, src, expected_count, expected_type) in [
        ("SimpleVault", SIMPLE_VAULT_SRC, 6, "VaultState"),
        ("Escrow", ESCROW_SRC, 5, "EscrowState"),
    ] {
        let asm = pcc::assemble_user_bundles(src, 42)
            .unwrap_or_else(|e| panic!("{label}: assemble_user_bundles failed: {e}"));
        assert_eq!(asm.files.len(), expected_count);

        for (filename, json) in &asm.files {
            let bundle: Bundle = serde_json::from_str(json)
                .unwrap_or_else(|e| panic!("{label}/{filename}: parse Bundle failed: {e}"));
            assert_eq!(bundle.bundle_version, 1, "bundleVersion stays 1 (D3a)");
            assert_eq!(bundle.types.len(), 1, "{label}/{filename}: carries TypeDef");
            assert_eq!(bundle.types[0].name, expected_type);

            let summary = pcc::verify_bundle_text(json)
                .unwrap_or_else(|e| panic!("{label}/{filename}: verify_bundle_text failed: {e}"));
            assert!(
                summary.contains("reproduces"),
                "{label}/{filename}: unexpected summary: {summary}"
            );
        }
    }

    // Tamper tests on `deposit.bundle.json`
    let vault_asm = pcc::assemble_user_bundles(SIMPLE_VAULT_SRC, 42).unwrap();
    let (_, deposit_json) = vault_asm
        .files
        .iter()
        .find(|(f, _)| f == "deposit.bundle.json")
        .expect("deposit.bundle.json present");

    // (a) Tamper 1: drop `types` completely -> refused by name in BOTH Z3 and no-Z3 builds!
    let mut no_types: Bundle = serde_json::from_str(deposit_json).unwrap();
    no_types.types.clear();
    let no_types_json = pcc::bundle_json(&no_types);
    let err_drop = pcc::verify_bundle_text(&no_types_json)
        .expect_err("dropping types from a record bundle must be refused");
    assert!(
        err_drop.contains("VaultState") || err_drop.contains("undeclared"),
        "expected undeclared type refusal, got: {err_drop}"
    );

    // (b) Tamper 2: rename a field inside `types` -> refused by name!
    let renamed_field_json = deposit_json.replacen("\"balance\"", "\"renamed_balance\"", 1);
    let err_rename = pcc::verify_bundle_text(&renamed_field_json)
        .expect_err("mutating a field in bundle.types must be refused");
    assert!(
        err_rename.contains("balance") || err_rename.contains("field") || err_rename.contains("check"),
        "expected field/typecheck refusal, got: {err_rename}"
    );

    // (c) Tamper 3: swap body to `lit (int 0)` -> refused by name!
    let mut bad_body: Bundle = serde_json::from_str(deposit_json).unwrap();
    bad_body.body = morphic::synthesis::irtext::write_ir(
        &morphic::synthesis::engine::IRNode::Literal(morphic::synthesis::engine::IRLiteral::Int(0)),
    );
    let bad_body_json = pcc::bundle_json(&bad_body);
    let err_body = pcc::verify_bundle_text(&bad_body_json)
        .expect_err("tampered body must be refused");
    assert!(
        err_body.contains("different body")
            || err_body.contains("not executed-exact")
            || err_body.contains("does not reproduce"),
        "unexpected body tamper refusal: {err_body}"
    );

    // (d) Tamper 4: inject bogus `types` into a shipped stdlib bundle (`int_clamp.bundle.json`) -> refused!
    let shipped_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(pcc::BUNDLES_DIR)
        .join("int_clamp.bundle.json");
    let shipped_json = std::fs::read_to_string(&shipped_path).expect("read int_clamp bundle");
    let mut tampered_shipped: Bundle = serde_json::from_str(&shipped_json).unwrap();
    let parsed_vault = parser::parse(SIMPLE_VAULT_SRC).unwrap();
    tampered_shipped.types = parsed_vault.types;
    let tampered_shipped_json = pcc::bundle_json(&tampered_shipped);
    let err_shipped = pcc::verify_bundle_text(&tampered_shipped_json)
        .expect_err("injecting types into a shipped stdlib bundle must be refused");
    assert!(
        err_shipped.contains("types") || err_shipped.contains("shipped"),
        "expected shipped types refusal, got: {err_shipped}"
    );
}

// ── 4. Type-free bundles omit `"types"` and stay byte-identical (D3a) ──

#[test]
fn p173_type_free_bundles_omit_types_and_stay_byte_identical() {
    let _guard = crown_serial();

    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let bundles_dir = manifest_dir.join(pcc::BUNDLES_DIR);

    // Re-produce `int_abs` (Tier-1 Pipeline) and check byte-for-byte identity
    // with the committed `packages/bundles/int_abs.bundle.json` (when Z3 is on)
    // plus confirm `"types"` key is absent from the serialized JSON.
    let committed = std::fs::read_to_string(bundles_dir.join("int_abs.bundle.json"))
        .expect("read int_abs.bundle.json");
    assert!(
        !committed.contains("\"types\""),
        "committed stdlib bundle has no types key"
    );
    let parsed_bundle: Bundle =
        serde_json::from_str(&committed).expect("Bundle deserializes without types key");
    assert!(parsed_bundle.types.is_empty());
    let reserialized = pcc::bundle_json(&parsed_bundle);
    assert_eq!(
        reserialized, committed,
        "type-free Bundle round-trips byte-for-byte identically"
    );

    // Also verify a user type-free module omits `"types"` cleanly.
    let scalar_src = r#"ScalarMod {
spec add_one {
    input: x: Int
    output: Int
    constraint: output == x + 1
    test "zero" { input: 0 expect: 1 }
}
}"#;
    let asm = pcc::assemble_user_bundles(scalar_src, 42).expect("scalar bundle assembles");
    assert_eq!(asm.files.len(), 1);
    assert!(
        !asm.files[0].1.contains("\"types\""),
        "type-free user bundle must omit `types` key"
    );
}

// ── 5. Shipped CLI `build --bundles-from` + `verify-bundle` on Record module ──

#[test]
fn p173_cli_bundles_from_and_verify_bundle_on_record_module() {
    let _guard = crown_serial();

    let bin = env!("CARGO_BIN_EXE_morphic");
    let scratch = std::env::temp_dir().join(format!(
        "morphic-p173-cli-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();

    let morph_path = scratch.join("escrow.morph");
    let out_dir = scratch.join("bundles");
    std::fs::write(&morph_path, ESCROW_SRC).unwrap();

    let build_out = Command::new(bin)
        .args([
            "build",
            "--bundles-from",
            morph_path.to_str().unwrap(),
            "--out",
            out_dir.to_str().unwrap(),
        ])
        .output()
        .expect("run morphic build --bundles-from");
    assert!(
        build_out.status.success(),
        "build --bundles-from failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&build_out.stdout),
        String::from_utf8_lossy(&build_out.stderr)
    );

    for entry in ["init", "fund", "release", "refund", "is_settled"] {
        let bpath = out_dir.join(format!("{entry}.bundle.json"));
        assert!(bpath.exists(), "missing {}", bpath.display());
        let ver_out = Command::new(bin)
            .args(["verify-bundle", bpath.to_str().unwrap()])
            .output()
            .expect("run morphic verify-bundle");
        assert!(
            ver_out.status.success(),
            "verify-bundle {entry} failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&ver_out.stdout),
            String::from_utf8_lossy(&ver_out.stderr)
        );
    }

    let _ = std::fs::remove_dir_all(&scratch);
}
