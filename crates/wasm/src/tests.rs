use super::*;
use crate::engine::{Budget, compile, execute};
use serde_json::json;
use wgss_kernel_api::Context;

const BASE: &str = r#"(module
(import "wgss_host_v1" "random_u64" (func $random (result i64)))
(memory (export "memory") 1 2)
(global $hidden (mut i32) (i32.const 0))
(func (export "wgss_alloc") (param i32)(result i32) i32.const 1024)
(func (export "wgss_call") (param i32 i32)(result i32) i32.const 0)
(func (export "wgss_response_ptr") (result i32) i32.const 128)
(func (export "wgss_response_len") (result i32) i32.const 1)
)"#;

fn wasm(source: &str) -> Vec<u8> {
    wat::parse_str(source).unwrap()
}
fn body(code: &str) -> String {
    BASE.replace(
        "i32.const 0)\n(func (export",
        &format!("{code} i32.const 0)\n(func (export"),
    )
}
#[derive(Default)]
struct Probe {
    draws: u32,
    published: u32,
}
impl Context for Probe {
    fn random(&mut self) -> u64 {
        self.draws += 1;
        42
    }
    fn step(&self) -> u64 {
        1
    }
    fn note(&mut self, _: String) {
        panic!("unexpected note")
    }
    fn publish(&mut self, _: &str, _: u32, _: Value) -> Result<(), String> {
        self.published += 1;
        Ok(())
    }
}

#[test]
fn preflight_never_executes_guest_and_rejects_non_profile_modules() {
    assert!(compile(&wasm(&body("unreachable")), true).is_ok());
    assert!(compile(&wasm(BASE), false).is_err());
    for src in [
        BASE.replace("wgss_host_v1", "wasi_snapshot_preview1"),
        BASE.replace("random_u64", "unknown"),
        BASE.replace("result i64", "result i32"),
        BASE.replace("1 2)", "1)"),
        BASE.replace("1 2)", "1 129)"),
        BASE.replace("(param i32 i32)", "(param i32)"),
        BASE.replace("(global", "(func $start unreachable)(start $start)(global"),
        body("i32.const 1 i32.extend8_s drop"),
        body("i32.const 0 i32.const 0 i32.const 0 memory.copy"),
    ] {
        assert!(compile(&wasm(&src), true).is_err(), "{src}")
    }
}

#[test]
fn rng_requires_business_phase_and_stops_at_limit() {
    let mut ctx = Probe::default();
    let b = Budget::default();
    let rng = "call $random drop";
    let guest = compile(&wasm(&body(rng)), true).unwrap();
    assert!(execute(&guest, &b, b"x", Some(&mut ctx)).is_err());
    assert!(b.run(|| execute(&guest, &b, b"x", None)).is_err());
    for marker in ["i32.const 1024", "i32.const 128", "i32.const 1)\n)"] {
        let src = BASE.replace(marker, &format!("{rng} {marker}"));
        let m = compile(&wasm(&src), true).unwrap();
        assert!(b.run(|| execute(&m, &b, b"x", Some(&mut ctx))).is_err());
    }
    assert_eq!(ctx.draws, 0);
    let m = compile(&wasm(&body(&"call $random drop ".repeat(65))), true).unwrap();
    assert!(b.run(|| execute(&m, &b, b"x", Some(&mut ctx))).is_err());
    assert_eq!(ctx.draws, RNG);
}

#[test]
fn traps_pointers_memory_and_fuel() {
    for marker in [
        "i32.const 1024",
        "i32.const 0)\n(func",
        "i32.const 128",
        "i32.const 1)\n)",
    ] {
        let src = BASE.replace(marker, &format!("(loop br 0) {marker}"));
        let code = compile(&wasm(&src), true).unwrap();
        let b = Budget::default();
        b.set_test_limit(10000, CALLS);
        let error = execute(&code, &b, b"x", None).unwrap_err();
        assert!(error.to_string().contains("fuel"), "{error}");
    }
    for src in [
        BASE.replace("i32.const 1024", "i32.const -1"),
        BASE.replace("i32.const 1024", "i32.const 0"),
        BASE.replace("i32.const 128", "i32.const -1"),
        BASE.replace("i32.const 1)\n)", "i32.const 1572865)\n)"),
        body("i32.const 2 memory.grow drop"),
        body("unreachable"),
        body("i32.const 7 return"),
    ] {
        let code = compile(&wasm(&src), true).unwrap();
        let b = Budget::default();
        assert!(b.run(|| execute(&code, &b, b"x", None)).is_err());
    }
    let src = BASE.replace(
        "i32.const 1)\n)",
        "i32.const 1 memory.grow drop i32.const 128 i32.const 77 i32.store8 i32.const 1)\n)",
    );
    let b = Budget::default();
    let code = compile(&wasm(&src), true).unwrap();
    assert_eq!(b.run(|| execute(&code, &b, b"x", None)).unwrap(), [77]);
}

#[test]
fn global_is_ephemeral_and_budget_is_shared() {
    let code = body("i32.const 128 global.get $hidden i32.store8 i32.const 1 global.set $hidden");
    let a = compile(&wasm(&code), true).unwrap();
    let b = compile(&wasm(&code), true).unwrap();
    let budget = Budget::default();
    budget.set_test_limit(OPERATION, 2);
    for module in [&a, &a] {
        assert_eq!(execute(module, &budget, b"x", None).unwrap(), [0]);
    }
    assert!(execute(&b, &budget, b"x", None).is_err());
    assert_eq!(
        budget.run(|| execute(&b, &budget, b"x", None)).unwrap(),
        [0]
    );
}

#[test]
fn bounded_integer_json() {
    for bytes in [
        br#"{"x":{"one":1,"\u006fne":2}}"#.as_slice(),
        b"0.5",
        b"9007199254740992",
        b"-9007199254740992",
        b"\xff",
        b"\xef\xbb\xbf1",
    ] {
        assert!(crate::json::parse(bytes).is_err());
    }
    let deep = format!("{}0{}", "[".repeat(33), "]".repeat(33));
    assert!(crate::json::parse(deep.as_bytes()).is_err());
    assert!(crate::json::parse(b"9007199254740991").is_ok());
    assert!(crate::json::encode(&json!(vec![0; ARRAY + 1]), WIRE).is_err());
}

// Return a fixed guest reply. A write-shaped reply is necessarily invalid
// for the second, read-only validate_state call.
fn fixed(reply: Value) -> adapter::Guest {
    let bytes = reply.to_string();
    let data = bytes
        .bytes()
        .map(|b| format!("\\{b:02x}"))
        .collect::<String>();
    let code = BASE
        .replace("1 2)", "18 18)")
        .replace("i32.const 1024", "i32.const 8192")
        .replace(
            "i32.const 1)\n)",
            &format!(
                "i32.const {}) (data (i32.const 128) \"{}\"))",
                bytes.len(),
                data
            ),
        );
    adapter::Guest {
        resources: Default::default(),
        code: compile(&wasm(&code), true).unwrap(),
        budget: Budget::default(),
        identity: json!({}),
        config: json!({}),
        state: json!(0),
        meta: Manifest {
            id: "a".into(),
            version: "1.0.0".into(),
            kernel_api: 1,
            state_schema: 1,
            services: Services::default(),
            updates: false,
            requires: vec![],
            commands: vec![("add".into(), 1)],
            queries: vec![],
            publishes: vec![("x".into(), 1)],
            subscribes: vec![],
        },
    }
}
#[test]
fn validation_precedes_effects_and_shares_budget() {
    let event = json!({"name":"x","schema":1,"payload":null});
    let mut ctx = Probe::default();
    let msg = Message {
        module_id: "a".into(),
        name: "add".into(),
        schema: 1,
        payload: Value::Null,
    };
    for count in [1, EFFECTS + 1] {
        let mut g = fixed(
            json!({"status":"applied","result":null,"next_state":9,"events":vec![&event;count],"notes":[]}),
        );
        let b = g.budget.clone();
        assert!(matches!(b.run(|| g.query(&msg)), Err(Failure::Fault(_))));
        b.set_test_limit(OPERATION, 1);
        let Err(Failure::Fault(reason)) = g.command(&msg, &mut ctx) else {
            panic!("invalid write accepted")
        };
        assert!(
            reason.contains(if count == 1 {
                "operation limit"
            } else {
                "effect limit"
            }),
            "{reason}"
        );
        assert!(matches!(
            b.run(|| g.command(&msg, &mut ctx)),
            Err(Failure::Fault(_))
        ));
        assert_eq!(ctx.published, 0);
        assert_eq!(g.state, json!(0));
    }
    let g = fixed(json!({"status":"applied","result":null}));
    g.budget.set_test_limit(OPERATION, 1);
    g.validate_event(&msg).unwrap();
    assert!(matches!(g.query(&msg), Err(Failure::Fault(_))));
}

#[test]
fn draft2_execution_limits() {
    assert_eq!(POLICY, "wasmi-2.0.6-core32-draft2");
    assert_eq!(MODULES, 64);
    assert_eq!(CALLBACK, 50_000_000);
    assert_eq!(OPERATION, 300_000_000);
    assert_eq!(WIRE, 1_572_864);
}

#[test]
fn state_and_result_limits() {
    let mut g = fixed(json!({"status":"applied","result":null}));
    // 64 strings, two quotes each, 63 commas and two brackets.
    let mut chunks = vec!["a".repeat(TEXT - 3); 64];
    chunks[0].pop();
    let large = json!(chunks);
    assert_eq!(large.to_string().len(), 1024 * 1024);
    let started = std::time::Instant::now();
    for _ in 0..20 {
        g.budget
            .clone()
            .run(|| g.restore(json!({"state":large})))
            .unwrap();
        assert_eq!(g.export().unwrap()["state"], large);
    }
    println!(
        "20 x {} state bytes: {:?}",
        large.to_string().len(),
        started.elapsed()
    );
    chunks[0].push('a');
    let too_large = json!(chunks);
    assert_eq!(too_large.to_string().len(), STATE + 1);
    assert!(
        g.budget
            .clone()
            .run(|| g.restore(json!({"state":too_large})))
            .is_err()
    );
    assert_eq!(g.export().unwrap()["state"], large);
}

#[test]
fn illegal_effects_and_read_only_random_fault() {
    let mut g = fixed(json!({"status":"applied","result":null}));
    let msg = Message {
        module_id: "a".into(),
        name: "test".into(),
        schema: 1,
        payload: Value::Null,
    };
    for field in ["notes", "events", "next_state", "extra"] {
        let mut reply = json!({"status":"applied","result":null});
        reply[field] = json!([]);
        let read = fixed(reply);
        assert!(matches!(
            read.budget.run(|| read.query(&msg)),
            Err(Failure::Fault(_))
        ));
    }
    g.code = compile(&wasm(&body("call $random drop")), true).unwrap();
    assert!(matches!(
        g.budget.run(|| g.query(&msg)),
        Err(Failure::Fault(_))
    ));
    assert!(
        g.budget
            .run(|| g.validate_event(&msg))
            .unwrap_err()
            .contains("random forbidden")
    );
    let budget = g.budget.clone();
    assert!(
        budget
            .run(|| g.restore(json!({"state":0})))
            .unwrap_err()
            .contains("random forbidden")
    );
}
