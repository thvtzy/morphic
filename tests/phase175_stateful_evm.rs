//! Phase 175 — Real `solc@0.8.28` (0 errors, 0 warnings) + Real Shanghai EVM
//! Stateful Execution, Storage Persistence, and Atomic Revert Rollback
//! (`IKONIK_19_SCOPE.md` §7, D8a).
//!
//! Drives the extended `tests/solidity_evm_runner.cjs` (`ctorArgs`,
//! `expectDeployRevert`, sequential interleaved `steps`) against the same
//! pinned scratch harness (`target/solidity-harness/`: `solc@0.8.28`,
//! `@ethereumjs/evm@3.1.1`, `ethers@6.13.4`).

#![cfg(not(feature = "wasm-playground"))]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use morphic::codegen::solidity;
use serde_json::{json, Value as JsonValue};

fn harness_serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn npm_cmd() -> &'static str {
    if cfg!(windows) {
        "npm.cmd"
    } else {
        "npm"
    }
}

fn ensure_harness_dir() -> Option<PathBuf> {
    let node_ok = Command::new("node")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let npm_ok = Command::new(npm_cmd())
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !node_ok || !npm_ok {
        println!("P175|evm|node/npm ABSENT in this environment; stateful EVM harness skipped");
        return None;
    }

    let dir = repo_root().join("target").join("solidity-harness");
    let solc_marker = dir.join("node_modules").join("solc").join("package.json");
    let evm_marker = dir
        .join("node_modules")
        .join("@ethereumjs")
        .join("evm")
        .join("package.json");
    let ethers_marker = dir.join("node_modules").join("ethers").join("package.json");

    if !(solc_marker.exists() && evm_marker.exists() && ethers_marker.exists()) {
        std::fs::create_dir_all(&dir).expect("create target/solidity-harness");
        let out = Command::new(npm_cmd())
            .args([
                "--prefix",
                dir.to_str().unwrap(),
                "install",
                "--no-save",
                "--no-audit",
                "--no-fund",
                "solc@0.8.28",
                "@ethereumjs/evm@3.1.1",
                "ethers@6.13.4",
            ])
            .output()
            .expect("npm install pinned solidity harness");
        assert!(
            out.status.success(),
            "npm install pinned solidity harness failed:\nstdout: {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Some(dir)
}

fn run_evm_plan(harness_dir: &Path, label: &str, plan: &JsonValue) -> String {
    let plan_path = std::env::temp_dir().join(format!(
        "morphic-p175-{label}-{}.json",
        std::process::id()
    ));
    std::fs::write(&plan_path, serde_json::to_string_pretty(plan).unwrap())
        .expect("write evm plan json");

    let runner = repo_root().join("tests").join("solidity_evm_runner.cjs");
    let out = Command::new("node")
        .args([
            runner.to_str().unwrap(),
            harness_dir.to_str().unwrap(),
            plan_path.to_str().unwrap(),
        ])
        .output()
        .expect("node solidity_evm_runner.cjs runs");

    let _ = std::fs::remove_file(&plan_path);

    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(
        out.status.success(),
        "stateful EVM harness `{label}` failed:\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("EVM-OK") && stdout.contains("warnings=0"),
        "stateful EVM harness `{label}` missing EVM-OK/warnings=0:\n{stdout}"
    );
    stdout.trim().to_string()
}

// ── 1. SimpleVault: constructor revert, multi-tx lifecycle, atomic rollback & Panic(0x11) ──

#[test]
fn p175_simple_vault_stateful_evm_and_atomic_rollback() {
    let _guard = harness_serial();
    let Some(harness_dir) = ensure_harness_dir() else {
        return;
    };

    let vault_src =
        std::fs::read_to_string(repo_root().join("examples/contracts/simple_vault.morph")).unwrap();
    let asm = solidity::assemble_user_contract_with_state(&vault_src, 42, Some("VaultState"))
        .expect("SimpleVault stateful assembly succeeds");

    // 2^255 - 1 (int256 max) — depositing this on top of balance 100 triggers Panic(0x11)
    let int256_max = "57896044618658097711785492504343953926634992332820282019728792003956564819967";

    let plan = json!({
        "contracts": [
            {
                "file": asm.contract_file,
                "contract": asm.contract_name,
                "source": asm.contract_source,
                "ctorArgs": ["-1"],
                "expectDeployRevert": { "expectReason": "Precondition violated" }
            },
            {
                "file": asm.contract_file,
                "contract": asm.contract_name,
                "source": asm.contract_source,
                "ctorArgs": ["100"],
                "steps": [
                    { "kind": "call", "fn": "state", "args": [], "expect": ["100", "100", "0", false] },
                    { "kind": "call", "fn": "invariant", "args": [], "expect": true },
                    { "kind": "call", "fn": "available", "args": [], "expect": "100" },
                    { "kind": "call", "fn": "deposit", "args": ["250"], "expect": ["350", "350", "0", false] },
                    { "kind": "call", "fn": "available", "args": [], "expect": "350" },
                    { "kind": "call", "fn": "invariant", "args": [], "expect": true },
                    { "kind": "revert", "fn": "deposit", "args": ["0"], "expectReason": "Precondition violated" },
                    { "kind": "revert", "fn": "withdraw", "args": ["999"], "expectReason": "Precondition violated" },
                    { "kind": "call", "fn": "state", "args": [], "expect": ["350", "350", "0", false] },
                    { "kind": "call", "fn": "set_paused", "args": [true], "expect": ["350", "350", "0", true] },
                    { "kind": "call", "fn": "available", "args": [], "expect": "0" },
                    { "kind": "revert", "fn": "deposit", "args": ["10"], "expectReason": "Precondition violated" },
                    { "kind": "revert", "fn": "withdraw", "args": ["10"], "expectReason": "Precondition violated" },
                    { "kind": "call", "fn": "state", "args": [], "expect": ["350", "350", "0", true] },
                    { "kind": "call", "fn": "set_paused", "args": [false], "expect": ["350", "350", "0", false] },
                    { "kind": "call", "fn": "withdraw", "args": ["350"], "expect": ["0", "350", "350", false] },
                    { "kind": "call", "fn": "state", "args": [], "expect": ["0", "350", "350", false] },
                    { "kind": "call", "fn": "available", "args": [], "expect": "0" },
                    { "kind": "call", "fn": "invariant", "args": [], "expect": true },
                    { "kind": "revert", "fn": "withdraw", "args": ["1"], "expectReason": "Precondition violated" }
                ]
            },
            {
                "file": asm.contract_file,
                "contract": asm.contract_name,
                "source": asm.contract_source,
                "ctorArgs": ["100"],
                "steps": [
                    { "kind": "revert", "fn": "deposit", "args": [int256_max], "expectPanic": "0x11" },
                    { "kind": "call", "fn": "state", "args": [], "expect": ["100", "100", "0", false] },
                    { "kind": "call", "fn": "invariant", "args": [], "expect": true }
                ]
            }
        ]
    });

    let summary = run_evm_plan(&harness_dir, "simple_vault", &plan);
    println!("P175|simple_vault|{summary}");
}

// ── 2. Escrow: constructor revert, release path, refund path & mutual exclusion ──

#[test]
fn p175_escrow_stateful_evm_both_settlement_paths() {
    let _guard = harness_serial();
    let Some(harness_dir) = ensure_harness_dir() else {
        return;
    };

    let escrow_src =
        std::fs::read_to_string(repo_root().join("examples/contracts/escrow.morph")).unwrap();
    let asm = solidity::assemble_user_contract_with_state(&escrow_src, 42, Some("EscrowState"))
        .expect("Escrow stateful assembly succeeds");

    let plan = json!({
        "contracts": [
            {
                "file": asm.contract_file,
                "contract": asm.contract_name,
                "source": asm.contract_source,
                "ctorArgs": ["0"],
                "expectDeployRevert": { "expectReason": "Precondition violated" }
            },
            {
                "file": asm.contract_file,
                "contract": asm.contract_name,
                "source": asm.contract_source,
                "ctorArgs": ["500"],
                "steps": [
                    { "kind": "call", "fn": "state", "args": [], "expect": ["500", false, false, false] },
                    { "kind": "call", "fn": "is_settled", "args": [], "expect": false },
                    { "kind": "revert", "fn": "release", "args": [], "expectReason": "Precondition violated" },
                    { "kind": "revert", "fn": "refund", "args": [], "expectReason": "Precondition violated" },
                    { "kind": "call", "fn": "fund", "args": [], "expect": ["500", true, false, false] },
                    { "kind": "revert", "fn": "fund", "args": [], "expectReason": "Precondition violated" },
                    { "kind": "call", "fn": "release", "args": [], "expect": ["500", true, true, false] },
                    { "kind": "call", "fn": "is_settled", "args": [], "expect": true },
                    { "kind": "revert", "fn": "refund", "args": [], "expectReason": "Precondition violated" },
                    { "kind": "revert", "fn": "release", "args": [], "expectReason": "Precondition violated" },
                    { "kind": "call", "fn": "state", "args": [], "expect": ["500", true, true, false] }
                ]
            },
            {
                "file": asm.contract_file,
                "contract": asm.contract_name,
                "source": asm.contract_source,
                "ctorArgs": ["750"],
                "steps": [
                    { "kind": "call", "fn": "fund", "args": [], "expect": ["750", true, false, false] },
                    { "kind": "call", "fn": "refund", "args": [], "expect": ["750", true, false, true] },
                    { "kind": "call", "fn": "is_settled", "args": [], "expect": true },
                    { "kind": "revert", "fn": "release", "args": [], "expectReason": "Precondition violated" },
                    { "kind": "revert", "fn": "refund", "args": [], "expectReason": "Precondition violated" },
                    { "kind": "call", "fn": "state", "args": [], "expect": ["750", true, false, true] }
                ]
            }
        ]
    });

    let summary = run_evm_plan(&harness_dir, "escrow", &plan);
    println!("P175|escrow|{summary}");
}

// ── 3. Pure-record, nested struct, struct-with-list Eq helper on real EVM ──

#[test]
fn p175_pure_record_nested_struct_and_eq_helpers_evm() {
    let _guard = harness_serial();
    let Some(harness_dir) = ensure_harness_dir() else {
        return;
    };

    let geo_src = r#"GeoPure {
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
    let geo = solidity::assemble_user_contract(geo_src, 42).expect("GeoPure assembles");

    let batch_src = r#"BatchEq {
type Batch = { tag: String, vals: List<Int> }

spec same_batch {
    doc: "Structural equality of two batches with string and int-list fields."
    input: a: Batch, b: Batch
    output: Bool
    constraint: output == (a == b)
    test "same" {
        input: (Batch { tag: "v1", vals: [1, 2, 3] }, Batch { tag: "v1", vals: [1, 2, 3] })
        expect: true
    }
    test "diff_vals" {
        input: (Batch { tag: "v1", vals: [1, 2, 3] }, Batch { tag: "v1", vals: [1, 2, 4] })
        expect: false
    }
    test "diff_tag" {
        input: (Batch { tag: "v1", vals: [1, 2] }, Batch { tag: "v2", vals: [1, 2] })
        expect: false
    }
}
}"#;
    let batch = solidity::assemble_user_contract(batch_src, 42).expect("BatchEq assembles");

    let plan = json!({
        "contracts": [
            {
                "file": geo.contract_file,
                "contract": geo.contract_name,
                "source": geo.contract_source,
                "calls": [
                    { "fn": "shift_point", "args": [["1", "2"], "3", "4"], "expect": ["4", "6"] },
                    { "fn": "same_point", "args": [["2", "3"], ["2", "3"]], "expect": true },
                    { "fn": "same_point", "args": [["2", "3"], ["2", "4"]], "expect": false },
                    { "fn": "segment_dx", "args": [[["1", "0"], ["9", "5"], { "str": "ab" }]], "expect": "8" }
                ],
                "reverts": [
                    {
                        "fn": "segment_dx",
                        "args": [[["1", "0"], ["9", "5"], { "str": "" }]],
                        "expectReason": "Precondition violated"
                    }
                ]
            },
            {
                "file": batch.contract_file,
                "contract": batch.contract_name,
                "source": batch.contract_source,
                "calls": [
                    { "fn": "same_batch", "args": [[{ "str": "v1" }, ["1", "2", "3"]], [{ "str": "v1" }, ["1", "2", "3"]]], "expect": true },
                    { "fn": "same_batch", "args": [[{ "str": "v1" }, ["1", "2", "3"]], [{ "str": "v1" }, ["1", "2", "4"]]], "expect": false },
                    { "fn": "same_batch", "args": [[{ "str": "v1" }, ["1", "2"]], [{ "str": "v2" }, ["1", "2"]]], "expect": false },
                    { "fn": "same_batch", "args": [[{ "str": "v1" }, ["1", "2"]], [{ "str": "v1" }, ["1", "2", "3"]]], "expect": false }
                ],
                "reverts": []
            }
        ]
    });

    let summary = run_evm_plan(&harness_dir, "pure_records", &plan);
    println!("P175|pure_records|{summary}");
}
