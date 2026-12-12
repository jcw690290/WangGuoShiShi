mod assembly;
mod context;
mod snapshot;
use context::{ALGORITHM, Frame, seed};
use serde_json::Value;
use std::collections::BTreeMap;
use wgss_kernel_api::*;

type Result<T> = std::result::Result<T, Diagnostic>;
type Registry = BTreeMap<String, Entry>;
struct Entry {
    meta: Manifest,
    module: Box<dyn Module>,
}

fn invalid(id: &str, code: &'static str, reason: impl Into<String>) -> Diagnostic {
    Diagnostic {
        code,
        module_id: id.into(),
        operation: "assemble".into(),
        completed_step: "0".into(),
        attempted_step: "0".into(),
        reason: reason.into(),
    }
}
fn oversized(value: &Value, p: &Profile) -> bool {
    value.to_string().len() > p.max_payload as usize
}

pub struct Session {
    all: Registry,
    started: Vec<String>,
    profile: Profile,
    random: Random,
    pending: Vec<Event>,
    next: u64,
    completed: u64,
    fault: Option<Diagnostic>,
    notes: Vec<String>,
}
impl Drop for Session {
    fn drop(&mut self) {
        for id in self.started.iter().rev() {
            self.all.get_mut(id).unwrap().module.stop()
        }
    }
}
impl Session {
    pub fn create(profile: Profile, modules: Modules) -> Result<Self> {
        let (all, order) = assembly::assemble(modules, &profile)?;
        let streams = all
            .keys()
            .map(|id| (id.clone(), seed(id, profile.seed)))
            .collect();
        let mut s = Self {
            all,
            started: vec![],
            profile,
            random: Random {
                algorithm: ALGORITHM.into(),
                version: 1,
                streams,
            },
            pending: vec![],
            next: 1,
            completed: 0,
            fault: None,
            notes: vec![],
        };
        for id in order {
            let config = s.profile.config[&id].clone();
            s.invoke(&id, "init", 0, |m, c| {
                m.init(&config, c)
                    .map(|_| Value::Null)
                    .map_err(Failure::Fault)
            })?;
            s.started.push(id)
        }
        Ok(s)
    }
    pub fn completed(&self) -> u64 {
        self.completed
    }
    pub fn fault(&self) -> Option<&Diagnostic> {
        self.fault.as_ref()
    }
    pub fn enabled(&self) -> Vec<&str> {
        self.all.keys().map(String::as_str).collect()
    }
    pub fn notes(&self) -> &[String] {
        &self.notes
    }
    fn ready(&self) -> Result<()> {
        match &self.fault {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }
    fn diagnostic(
        &self,
        id: &str,
        op: &str,
        step: u64,
        code: &'static str,
        reason: String,
    ) -> Diagnostic {
        Diagnostic {
            operation: op.into(),
            completed_step: self.completed.to_string().into(),
            attempted_step: step.to_string().into(),
            ..invalid(id, code, reason)
        }
    }
    fn fail(&mut self, id: &str, op: &str, step: u64, reason: String) -> Diagnostic {
        let e = self.diagnostic(id, op, step, "Fault", reason);
        self.fault = Some(e.clone());
        e
    }
    fn invoke(
        &mut self,
        id: &str,
        op: &str,
        step: u64,
        f: impl FnOnce(&mut dyn Module, &mut dyn Context) -> Call,
    ) -> Result<Value> {
        let entry = self.all.get_mut(id).unwrap();
        let start = self.pending.len();
        let next_before = self.next;
        let notes_before = self.notes.len();
        let stream = self.random.streams.get_mut(id).unwrap();
        let stream_before = *stream;
        let mut ctx = Frame {
            meta: &entry.meta,
            profile: &self.profile,
            stream,
            pending: &mut self.pending,
            next: &mut self.next,
            step,
            error: None,
            notes: &mut self.notes,
        };
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let value = f(entry.module.as_mut(), &mut ctx);
            if let Some(reason) = ctx.error {
                return Err(Failure::Fault(reason));
            }
            for event in &ctx.pending[start..] {
                entry
                    .module
                    .validate_event(&event.message)
                    .map_err(Failure::Fault)?
            }
            value
        }))
        .unwrap_or_else(|_| Err(Failure::Fault("module panic".into())));
        match result {
            Ok(v) => Ok(v),
            Err(Failure::Rejected(r)) => {
                // Roll back kernel-owned effects only. Modules must not mutate on rejection.
                self.pending.truncate(start);
                self.next = next_before;
                *stream = stream_before;
                self.notes.truncate(notes_before);
                Err(self.diagnostic(id, op, step, "Rejected", r))
            }
            Err(Failure::Fault(r)) => Err(self.fail(id, op, step, r)),
        }
    }
    fn request(&mut self, msg: Message, query: bool) -> Outcome {
        if let Some(e) = self.fault() {
            return Outcome::Fault(e.clone());
        }
        self.notes.clear();
        let id = &msg.module_id;
        let op = if query {
            format!("query.{}", msg.name)
        } else {
            format!("dispatch.{}", msg.name)
        };
        let rejection = match self.all.get(id) {
            None => Some("unknown module"),
            Some(entry) => {
                let m = &entry.meta;
                let declared = if query { m.queries } else { m.commands };
                if !declared.contains(&(msg.name.as_str(), msg.schema)) {
                    Some("unknown message or schema")
                } else if oversized(&msg.payload, &self.profile) {
                    Some("payload limit")
                } else {
                    None
                }
            }
        };
        if let Some(r) = rejection {
            return Outcome::Rejected(self.diagnostic(
                id,
                &op,
                self.completed,
                "Rejected",
                r.into(),
            ));
        }
        match self.invoke(id, &op, self.completed, |m, c| {
            if query {
                m.query(&msg)
            } else {
                m.command(&msg, c)
            }
        }) {
            Ok(v) => Outcome::Applied(v),
            Err(e) if self.fault.is_some() => Outcome::Fault(e),
            Err(e) => Outcome::Rejected(e),
        }
    }
    pub fn dispatch(&mut self, msg: Message) -> Outcome {
        self.request(msg, false)
    }
    pub fn query(&mut self, msg: Message) -> Outcome {
        self.request(msg, true)
    }
    pub fn step(&mut self) -> Result<u64> {
        self.ready()?;
        self.notes.clear();
        let step = self
            .completed
            .checked_add(1)
            .ok_or_else(|| self.fail("kernel", "step", self.completed, "step exhausted".into()))?;
        let mut budget = self.profile.max_work;
        // Detach once. Every publication, including self-acknowledgements, goes to pending.
        for event in std::mem::take(&mut self.pending) {
            let msg = &event.message;
            let key = (msg.module_id.as_str(), msg.name.as_str(), msg.schema);
            let subscribers: Vec<_> = self
                .all
                .values()
                .filter(|e| e.meta.subscribes.contains(&key))
                .map(|e| e.meta.id)
                .collect();
            let op = format!("event.{}.{}#{}", msg.module_id, msg.name, event.seq);
            budget = budget
                .checked_sub(1)
                .ok_or_else(|| self.fail(&msg.module_id, &op, step, "work limit".into()))?;
            for id in subscribers {
                budget = budget
                    .checked_sub(1)
                    .ok_or_else(|| self.fail(id, &op, step, "work limit".into()))?;
                self.invoke(id, &op, step, |m, c| {
                    m.on_event(&event, c)
                        .map(|_| Value::Null)
                        .map_err(Failure::Fault)
                })?;
            }
        }
        for id in self.profile.update_order.clone() {
            budget = budget
                .checked_sub(1)
                .ok_or_else(|| self.fail(&id, "on_step", step, "work limit".into()))?;
            self.invoke(&id, "on_step", step, |m, c| {
                m.on_step(c).map(|_| Value::Null).map_err(Failure::Fault)
            })?;
        }
        self.completed = step;
        Ok(step)
    }
}
