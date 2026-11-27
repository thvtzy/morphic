//! Phase 174 — Record → Solidity `struct` emission, `--state <TypeName>`
//! stateful contract assembly, honesty refusals, and committed exhibits
//! (`examples/contracts/simple_vault.morph` & `escrow.morph`)
//! (`IKONIK_19_SCOPE.md` §4–§6).

#![cfg(not(feature = "wasm-playground"))]

use std::path::Path;
use std::process::Command;
use std::sync::Mutex;

use morphic::codegen::solidity;
use morphic::pcc;

fn crown_serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

// ── 1. Stateful assembly of committed SimpleVault & Escrow exhibits ──

#[test]
fn p174_stateful_assembly_simple_vault_and_escrow() {
    let _guard = crown_serial();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));

    // SimpleVault (6 specs)
    let vault_src =
        std::fs::read_to_string(root.join("examples/contracts/simple_vault.morph")).unwrap();
    let vault = solidity::assemble_user_contract_with_state(&vault_src, 42, Some("VaultState"))
        .expect("SimpleVault stateful assembly succeeds");
    assert_eq!(vault.contract_name, "SimpleVault");
    assert_eq!(vault.contract_file, "SimpleVault.sol");
    assert_eq!(vault.bundles.len(), 6);
    assert_eq!(vault.standings.len(), 6);

    let sol = &vault.contract_source;
    assert!(sol.contains("pragma solidity ^0.8.24;"));
    assert!(sol.contains("Proof boundary (D8a):"));
    assert!(sol.contains("Stateful proof boundary (D7a):"));
    assert!(sol.contains("struct VaultState {"));
    assert!(sol.contains("VaultState private _state;"));
    assert!(sol.contains("constructor(int256 initial_deposit)"));
    assert!(sol.contains("_state = _morphic_init(initial_deposit);"));
    assert!(sol.contains("function state() public view returns (VaultState memory)"));
    assert!(sol.contains("function deposit(int256 amount) public returns (VaultState memory)"));
    assert!(sol.contains("function withdraw(int256 amount) public returns (VaultState memory)"));
    assert!(sol.contains("function set_paused(bool next_paused) public returns (VaultState memory)"));
    assert!(sol.contains("function available() public view returns (int256)"));
    assert!(sol.contains("function invariant() public view returns (bool)"));
    assert!(sol.contains("function _morphic_deposit(VaultState memory s, int256 amount) internal pure returns (VaultState memory)"));
    assert!(!sol.contains("require(true"), "never emit require(true)");

    for (bname, bjson, sha) in &vault.bundles {
        assert!(
            sol.contains(&format!("bundle: {bname} | bundleSha256: {sha}")),
            "NatSpec must pin exact SHA-256 for {bname}"
        );
        pcc::verify_bundle_text(bjson)
            .unwrap_or_else(|e| panic!("SimpleVault/{bname} failed verify_bundle_text: {e}"));
    }

    // Escrow (5 specs, including 0-extra-arg transitions `fund`, `release`, `refund`)
    let escrow_src =
        std::fs::read_to_string(root.join("examples/contracts/escrow.morph")).unwrap();
    let escrow = solidity::assemble_user_contract_with_state(&escrow_src, 42, Some("EscrowState"))
        .expect("Escrow stateful assembly succeeds");
    assert_eq!(escrow.contract_name, "Escrow");
    assert_eq!(escrow.bundles.len(), 5);
    let esol = &escrow.contract_source;
    assert!(esol.contains("struct EscrowState {"));
    assert!(esol.contains("EscrowState private _state;"));
    assert!(esol.contains("constructor(int256 target_amount)"));
    assert!(esol.contains("function fund() public returns (EscrowState memory)"));
    assert!(esol.contains("_morphic_fund(_state)"));
    assert!(esol.contains("function release() public returns (EscrowState memory)"));
    assert!(esol.contains("function refund() public returns (EscrowState memory)"));
    assert!(esol.contains("function is_settled() public view returns (bool)"));
    assert!(!esol.contains("require(true"));

    for (bname, bjson, sha) in &escrow.bundles {
        assert!(esol.contains(&format!("bundle: {bname} | bundleSha256: {sha}")));
        pcc::verify_bundle_text(bjson)
            .unwrap_or_else(|e| panic!("Escrow/{bname} failed verify_bundle_text: {e}"));
    }
}

// ── 2. Pure-record contract (without `--state`) + nested struct + struct Eq ──

#[test]
fn p174_pure_record_nested_struct_and_eq_helper() {
    let _guard = crown_serial();

    let src = r#"GeoPure {
type Point = { x: Int, y: Int }
type Segment = { start: Point, end: Point, label: String }

spec shift_point {
    doc: "Translate a 2D point by (dx, dy)."
    input: p: Point, dx: Int, dy: Int
    output: Point
    constraint: output == Point { x: p.x + dx, y: p.y + dy }
    test "shift" { input: (Point { x: 1, y: 2 }, 3, 4) expect: Point { x: 4, y: 6 } }
}

spec same_point {
    doc: "Check structural equality of two points."
    input: a: Point, b: Point
    output: Bool
    constraint: output == (a == b)
    test "eq" { input: (Point { x: 2, y: 3 }, Point { x: 2, y: 3 }) expect: true }
    test "neq" { input: (Point { x: 2, y: 3 }, Point { x: 2, y: 4 }) expect: false }
}

spec segment_dx {
    doc: "Horizontal delta of a segment with non-empty label."
    input: seg: Segment
    output: Int
    require: len(seg.label) > 0
    constraint: output == seg.end.x - seg.start.x
    test "dx" {
        input: Segment { start: Point { x: 1, y: 0 }, end: Point { x: 9, y: 5 }, label: "ab" }
        expect: 8
    }
}
}"#;

    let asm = solidity::assemble_user_contract(src, 42)
        .expect("pure-record contract assembly without --state succeeds");
    let sol = &asm.contract_source;
    assert!(sol.contains("struct Point {"));
    assert!(sol.contains("struct Segment {"));
    assert!(sol.contains("Point start;"), "struct fields must omit `memory`");
    assert!(sol.contains("string label;"), "string struct fields must omit `memory`");
    assert!(sol.contains("function shift_point(Point memory p, int256 dx, int256 dy) public pure returns (Point memory)"));
    assert!(sol.contains("function _morphic_eq_Point(Point memory a, Point memory b) internal pure returns (bool)"));
    assert!(!sol.contains("_morphic_eq_Segment"), "unused eq helper must not be emitted");
    assert!(!sol.contains("private _state"), "pure-record contract must have no storage _state");
    assert!(!sol.contains("Stateful proof boundary (D7a):"));
}

// ── 3. Honesty refusals (cyclic struct, List<Record>, unsupported field, bad --state) ──

#[test]
fn p174_stateful_and_record_honesty_refusals() {
    let _guard = crown_serial();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let vault_src =
        std::fs::read_to_string(root.join("examples/contracts/simple_vault.morph")).unwrap();

    // (a) Undeclared --state type
    let err_undeclared =
        solidity::assemble_user_contract_with_state(&vault_src, 42, Some("NoSuchState"))
            .expect_err("undeclared --state must refuse");
    assert!(err_undeclared.contains("NoSuchState"), "{err_undeclared}");

    // (b) Missing `init` spec
    let no_init_src = r#"NoInit {
type S = { x: Int }
spec bump {
    input: s: S
    output: S
    constraint: output == S { x: s.x + 1 }
    test "t" { input: S { x: 0 } expect: S { x: 1 } }
}
}"#;
    let err_no_init = solidity::assemble_user_contract_with_state(no_init_src, 42, Some("S"))
        .expect_err("missing init must refuse");
    assert!(err_no_init.contains("init"), "{err_no_init}");

    // (c) Spec named `state` collides with auto-generated `state()` getter
    let collides_state = r#"Collides {
type S = { x: Int }
spec init {
    input: v: Int
    output: S
    constraint: output == S { x: v }
    test "t" { input: 1 expect: S { x: 1 } }
}
spec state {
    input: s: S
    output: Int
    constraint: output == s.x
    test "t" { input: S { x: 1 } expect: 1 }
}
}"#;
    let err_collide =
        solidity::assemble_user_contract_with_state(collides_state, 42, Some("S"))
            .expect_err("spec named `state` must refuse");
    assert!(err_collide.contains("state"), "{err_collide}");

    // (d) Cyclic/recursive struct refuses
    let cyclic_src = r#"Cyclic {
type Node = { val: Int, next: Node }
spec get_val {
    input: n: Node
    output: Int
    constraint: output == n.val
    test "t" { input: 0 expect: 0 }
}
}"#;
    // Even if admission refuses first or struct validation refuses upfront, nothing is emitted.
    let err_cyclic = solidity::assemble_user_contract(cyclic_src, 42)
        .expect_err("cyclic struct must refuse");
    assert!(
        err_cyclic.contains("recursive") || err_cyclic.contains("cyclic") || err_cyclic.contains("Node"),
        "{err_cyclic}"
    );

    // (e) Unsupported field type (`Float`) refuses
    let float_field_src = r#"BadField {
type Bad = { rate: Float }
spec id_int {
    input: x: Int
    output: Int
    constraint: output == x
    test "t" { input: 1 expect: 1 }
}
}"#;
    let err_float = solidity::assemble_user_contract_with_state(float_field_src, 42, Some("Bad"))
        .expect_err("Float field in struct must refuse");
    assert!(err_float.contains("Float"), "{err_float}");

    // (f) `List<Record>` refuses
    let list_rec_src = r#"ListRec {
type Item = { id: Int }
type Bag = { items: List<Item> }
spec count {
    input: b: Bag
    output: Int
    constraint: output == len(b.items)
    test "empty" { input: Bag { items: [] } expect: 0 }
}
}"#;
    let err_list_rec = solidity::assemble_user_contract(list_rec_src, 42)
        .expect_err("List<Record> must refuse");
    assert!(
        err_list_rec.contains("Item") || err_list_rec.contains("list element"),
        "{err_list_rec}"
    );
}

// ── 4. Shipped CLI `--contract-from ... --state ...`, single-spec record build & flag refusals ──

#[test]
fn p174_cli_stateful_contract_from_single_spec_and_flag_refusals() {
    let _guard = crown_serial();
    let bin = env!("CARGO_BIN_EXE_morphic");
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let scratch = std::env::temp_dir().join(format!("morphic-p174-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();

    // (a) `morphic build --contract-from examples/contracts/simple_vault.morph --state VaultState`
    let out_dir = scratch.join("vault-out");
    let res = Command::new(bin)
        .args([
            "build",
            "--contract-from",
            root.join("examples/contracts/simple_vault.morph").to_str().unwrap(),
            "--state",
            "VaultState",
            "--out",
            out_dir.to_str().unwrap(),
        ])
        .output()
        .expect("run morphic build --contract-from --state");
    assert!(
        res.status.success(),
        "CLI stateful build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&res.stdout),
        String::from_utf8_lossy(&res.stderr)
    );
    assert!(out_dir.join("SimpleVault.sol").exists());
    for entry in ["invariant", "init", "deposit", "withdraw", "set_paused", "available"] {
        let bp = out_dir.join(format!("{entry}.bundle.json"));
        assert!(bp.exists(), "missing {}", bp.display());
        let v = Command::new(bin)
            .args(["verify-bundle", bp.to_str().unwrap()])
            .output()
            .expect("verify-bundle");
        assert!(
            v.status.success(),
            "verify-bundle {entry} failed: {}",
            String::from_utf8_lossy(&v.stderr)
        );
    }

    // (b) `--state` without `--contract-from` refuses by name
    let bad_flag = Command::new(bin)
        .args([
            "build",
            root.join("examples/contracts/simple_vault.morph").to_str().unwrap(),
            "--target",
            "solidity",
            "--state",
            "VaultState",
        ])
        .output()
        .expect("run invalid --state without --contract-from");
    assert!(!bad_flag.status.success(), "--state without --contract-from must fail");
    let bad_stderr = String::from_utf8_lossy(&bad_flag.stderr);
    assert!(bad_stderr.contains("--state"), "unexpected stderr: {bad_stderr}");

    // (c) Single-spec `morphic build <record.morph> -O 1 --target solidity -o <out.sol>` works!
    let single_sol = scratch.join("single_vault.sol");
    let single_res = Command::new(bin)
        .args([
            "build",
            root.join("examples/contracts/simple_vault.morph").to_str().unwrap(),
            "-O",
            "1",
            "--target",
            "solidity",
            "-o",
            single_sol.to_str().unwrap(),
        ])
        .output()
        .expect("run single-spec record solidity build");
    assert!(
        single_res.status.success(),
        "single-spec record solidity build failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&single_res.stdout),
        String::from_utf8_lossy(&single_res.stderr)
    );
    let single_text = std::fs::read_to_string(&single_sol).unwrap();
    assert!(single_text.contains("struct VaultState {"));
    assert!(single_text.contains("function invariant(VaultState memory s) public pure returns (bool)"));

    let _ = std::fs::remove_dir_all(&scratch);
}
