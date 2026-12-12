use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use wgss_fixture_counter::ID as C;
use wgss_fixture_observer::ID as O;
use wgss_kernel::Session;
use wgss_kernel_api::*;
use wgss_kernel_lab::*;

#[test]
fn repeat_reorder_and_isolate() {
    let mut modules = available();
    modules.reverse();
    let mut a = Session::create(profile(true), modules).unwrap();
    let mut b = create(profile(true)).unwrap();
    let mut solo = create(profile(false)).unwrap();
    for n in 1..=20 {
        for s in [&mut a, &mut b, &mut solo] {
            for amount in [n, -1] {
                assert!(matches!(s.dispatch(add(amount)), Outcome::Applied(_)))
            }
            s.step().unwrap();
        }
        let snap = a.snapshot().unwrap();
        assert_eq!(snap, b.snapshot().unwrap());
        assert_eq!(
            snap.random.streams[C],
            solo.snapshot().unwrap().random.streams[C]
        );
        assert_ne!(snap.random.streams[C], snap.random.streams[O]);
        if n == 5 {
            b = Session::restore(snap, available()).unwrap()
        }
    }
    let data = read(&mut a, O, "summary");
    assert_eq!(data["changes"][1], json!({"seq":"2","step":"1","value":0}));
}

#[test]
fn invalid_restore_preserves_live_session() {
    let mut a = create(profile(true)).unwrap();
    a.dispatch(add(8));
    let original = a.snapshot().unwrap();
    let mut slot = Some(a);
    let encoded = json!(original);
    for (path, value) in [
        ("/format_version", json!(2)),
        ("/kernel_api", json!(2)),
        ("/random/version", json!(2)),
        ("/modules/fixture.counter/version", json!("wrong")),
        ("/modules/fixture.counter/state_schema", json!(0)),
        ("/modules/fixture.counter/state", json!({})),
        ("/random/streams", json!({})),
        ("/pending_events/0/seq", json!(2)),
        ("/pending_events/0/message/module_id", json!("unknown")),
        ("/pending_events/0/message/schema", json!(3)),
        ("/pending_events/0/message/payload", json!({})),
        ("/next_event_seq", json!(0)),
        ("/profile/update_order", json!([])),
        ("/profile/config/fixture.counter", json!(true)),
    ] {
        let mut v = encoded.clone();
        *v.pointer_mut(path).unwrap() = value;
        assert!(
            load(&mut slot, serde_json::from_value(v).unwrap()).is_err(),
            "{path}"
        );
        assert_eq!(slot.as_mut().unwrap().snapshot().unwrap(), original)
    }
    assert!(Session::restore(original.clone(), vec![]).is_err());
    let mut unknown = original.clone();
    unknown
        .modules
        .insert("missing".into(), original.modules[C].clone());
    unknown.profile.config.insert("missing".into(), json!({}));
    unknown.random.streams.insert("missing".into(), 1);
    assert!(load(&mut slot, unknown).is_err());
    assert_eq!(slot.unwrap().snapshot().unwrap(), original)
}
#[test]
fn envelope_and_limits() {
    let mut p = profile(true);
    p.max_queue = 1;
    let mut a = create(p).unwrap();
    a.dispatch(add(1));
    let before = a.snapshot().unwrap();
    for m in [
        Message {
            schema: 2,
            ..add(1)
        },
        message("bad", "add", json!({})),
        message(C, "wrong", json!({})),
        message(C, "add", json!("a".repeat(5000))),
    ] {
        assert!(matches!(a.dispatch(m), Outcome::Rejected(_)));
        assert_eq!(before, a.snapshot().unwrap());
    }
    assert!(matches!(a.dispatch(add(2)), Outcome::Fault(_)));
    assert!(a.snapshot().is_err());
    let mut p = profile(true);
    p.max_work = 2;
    let mut a = create(p).unwrap();
    a.dispatch(add(1));
    assert_eq!(a.step().unwrap_err().reason, "work limit");
    assert_eq!(a.completed(), 0);
}
type Log = Arc<Mutex<Vec<String>>>;
struct Probe(Manifest, Log, bool);
impl Module for Probe {
    fn manifest(&self) -> Manifest {
        self.0.clone()
    }
    fn init(&mut self, _: &Value, c: &mut dyn Context) -> Result<(), String> {
        if self.2 {
            return Err("init failure".into());
        }
        self.1.lock().unwrap().push(format!("+{}", self.0.id));
        if self.0.id == "b" {
            c.publish("ping", 1, json!({}))?
        }
        Ok(())
    }
    fn command(&mut self, msg: &Message, c: &mut dyn Context) -> Call {
        match msg.name.as_str() {
            "reject_after_publish" => {
                c.random();
                c.publish("ping", 1, json!({})).map_err(Failure::Fault)?;
                c.note("discard this note".into());
                Err(Failure::Rejected("probe rejection".into()))
            }
            "draw" => Ok(json!(c.random())),
            _ => Err(Failure::Fault("unexpected probe command".into())),
        }
    }
    fn validate_event(&self, _: &Message) -> Result<(), String> {
        Ok(())
    }
    fn on_event(&mut self, _: &Event, c: &mut dyn Context) -> Result<(), String> {
        self.1
            .lock()
            .unwrap()
            .push(format!("{}@{}", self.0.id, c.step()));
        c.random();
        Ok(())
    }
    fn on_step(&mut self, _: &mut dyn Context) -> Result<(), String> {
        self.1.lock().unwrap().push(self.0.id.into());
        Ok(())
    }
    fn stop(&mut self) {
        self.1.lock().unwrap().push(format!("-{}", self.0.id))
    }
    fn export(&self) -> Result<Value, String> {
        Ok(json!({}))
    }
    fn restore(&mut self, _: Value) -> Result<(), String> {
        Ok(())
    }
}
fn pair() -> (Profile, Manifest, Manifest) {
    let mut p = profile(false);
    p.config = [("a".into(), json!({})), ("b".into(), json!({}))].into();
    p.update_order = vec!["a".into(), "b".into()];
    let b = Manifest {
        id: "b",
        version: "1",
        kernel_api: API,
        state_schema: 1,
        requires: &[],
        commands: &[],
        queries: &[],
        publishes: &[("ping", 1)],
        subscribes: &[("b", "ping", 1)],
        updates: true,
    };
    let a = Manifest {
        id: "a",
        requires: &[("b", "1")],
        publishes: &[],
        ..b.clone()
    };
    (p, a, b)
}
fn probes(a: Manifest, b: Manifest, l: &Log, fail: bool) -> Modules {
    vec![
        Box::new(Probe(b, l.clone(), false)),
        Box::new(Probe(a, l.clone(), fail)),
    ]
}
#[test]
fn lifecycle_and_stable_subscribers() {
    let (p, a, b) = pair();
    let log = Log::default();
    assert!(Session::create(p.clone(), probes(a.clone(), b.clone(), &log, true)).is_err());
    assert_eq!(*log.lock().unwrap(), ["+b", "-b"]);
    log.lock().unwrap().clear();
    let mut s = Session::create(p, probes(a.clone(), b.clone(), &log, false)).unwrap();
    s.step().unwrap();
    let snap = s.snapshot().unwrap();
    drop(s);
    assert_eq!(
        *log.lock().unwrap(),
        ["+b", "+a", "a@1", "b@1", "a", "b", "-a", "-b"]
    );
    let mut restored = Session::restore(snap.clone(), probes(a, b, &log, false)).unwrap();
    assert_eq!(restored.snapshot().unwrap(), snap);
}
#[test]
fn rejection_preserves_pending_events_sequence_and_randomness() {
    let (p, a, mut b) = pair();
    b.commands = &[("reject_after_publish", 1), ("draw", 1)];
    let tail = Log::default();
    let control_log = Log::default();
    let mut rejected =
        Session::create(p.clone(), probes(a.clone(), b.clone(), &tail, false)).unwrap();
    let mut control =
        Session::create(p, probes(a.clone(), b.clone(), &control_log, false)).unwrap();
    let before = rejected.snapshot().unwrap();
    assert_eq!(before.pending_events.len(), 1);
    assert_eq!(before.pending_events[0].seq, 1);
    assert_eq!(before.next_event_seq, 2);
    assert_eq!(control.snapshot().unwrap(), before);

    assert!(matches!(
        rejected.dispatch(message("b", "reject_after_publish", json!({}))),
        Outcome::Rejected(d) if d.reason == "probe rejection"
    ));
    let after = rejected.snapshot().unwrap();
    assert_eq!(after, before);
    assert!(rejected.notes().is_empty());

    let restored_log = Log::default();
    let mut restored = Session::restore(after, probes(a, b, &restored_log, false)).unwrap();
    restored_log.lock().unwrap().clear();
    for session in [&mut rejected, &mut restored, &mut control] {
        session.step().unwrap();
    }
    assert_eq!(*restored_log.lock().unwrap(), ["a@1", "b@1", "a", "b"]);
    let draw = message("b", "draw", json!({}));
    let expected = control.dispatch(draw.clone());
    assert!(matches!(expected, Outcome::Applied(_)));
    assert_eq!(restored.dispatch(draw.clone()), expected);
    assert_eq!(rejected.dispatch(draw), expected);
    assert_eq!(restored.snapshot().unwrap(), control.snapshot().unwrap());
}
#[test]
fn assembly_errors() {
    let (p, a, b) = pair();
    let check = |p, a, b, code| {
        let err = Session::create(p, probes(a, b, &Log::default(), false))
            .err()
            .unwrap();
        assert_eq!(err.code, code);
        assert!(!err.module_id.is_empty())
    };
    check(p.clone(), a.clone(), a.clone(), "duplicate");
    check(
        p.clone(),
        a.clone(),
        Manifest {
            requires: &[("a", "1")],
            ..b.clone()
        },
        "cycle",
    );
    check(
        p.clone(),
        a.clone(),
        Manifest {
            version: "2",
            ..b.clone()
        },
        "dependency",
    );
    check(
        p.clone(),
        Manifest {
            requires: &[("missing", "1")],
            ..a.clone()
        },
        b.clone(),
        "dependency",
    );
    check(
        p.clone(),
        Manifest {
            kernel_api: 2,
            ..a.clone()
        },
        b.clone(),
        "manifest",
    );
    check(
        p.clone(),
        Manifest {
            subscribes: &[("b", "ping", 2)],
            ..a.clone()
        },
        b.clone(),
        "subscription",
    );
    check(
        p.clone(),
        Manifest {
            commands: &[("x", 1), ("x", 1)],
            ..a.clone()
        },
        b.clone(),
        "declaration",
    );
    for ids in [vec!["a"], vec!["a", "a"], vec!["a", "b", "z"]] {
        check(
            Profile {
                update_order: ids.into_iter().map(String::from).collect(),
                ..p.clone()
            },
            a.clone(),
            b.clone(),
            "update_order",
        )
    }
}
