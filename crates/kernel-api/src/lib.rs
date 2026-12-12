//! Trusted, statically linked module contract. No host or session handles.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

pub const API: u32 = 1;
#[derive(Clone, Debug, Serialize)]
pub struct Manifest {
    pub id: &'static str,
    pub version: &'static str,
    pub kernel_api: u32,
    pub state_schema: u32,
    /// Exact implementation versions.
    pub requires: &'static [(&'static str, &'static str)],
    pub commands: &'static [(&'static str, u32)],
    pub queries: &'static [(&'static str, u32)],
    pub publishes: &'static [(&'static str, u32)],
    pub subscribes: &'static [(&'static str, &'static str, u32)],
    pub updates: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub module_id: String,
    pub name: String,
    pub schema: u32,
    pub payload: Value,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub seq: u64,
    pub message: Message,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub config: BTreeMap<String, Value>,
    pub update_order: Vec<String>,
    pub seed: u64,
    pub max_queue: u32,
    pub max_payload: u32,
    pub max_work: u32,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ModuleState {
    pub version: String,
    pub state_schema: u32,
    pub state: Value,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Random {
    pub algorithm: String,
    pub version: u32,
    pub streams: BTreeMap<String, u64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub format_version: u32,
    pub kernel_api: u32,
    pub completed_step: u64,
    pub profile: Profile,
    pub modules: BTreeMap<String, ModuleState>,
    pub random: Random,
    pub pending_events: Vec<Event>,
    pub next_event_seq: u64,
}
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub module_id: String,
    pub operation: String,
    pub completed_step: Box<str>,
    pub attempted_step: Box<str>,
    pub reason: String,
}
#[derive(Debug, Serialize, PartialEq)]
pub enum Outcome {
    Applied(Value),
    Rejected(Diagnostic),
    Fault(Diagnostic),
}
#[derive(Debug)]
pub enum Failure {
    Rejected(String),
    Fault(String),
}
pub type Call = Result<Value, Failure>;
pub trait Context {
    fn step(&self) -> u64;
    fn random(&mut self) -> u64;
    fn publish(&mut self, name: &str, schema: u32, payload: Value) -> Result<(), String>;
    fn note(&mut self, text: String);
}
pub trait Module: Send {
    fn manifest(&self) -> Manifest;
    fn init(&mut self, config: &Value, ctx: &mut dyn Context) -> Result<(), String>;
    fn stop(&mut self) {}
    /// Validate before mutating module state or performing external side effects.
    /// On rejection, the kernel discards this call's events, RNG draws, and notes.
    /// Publishing errors and invalid events are still faults.
    fn command(&mut self, _msg: &Message, _ctx: &mut dyn Context) -> Call {
        Err(Failure::Fault("missing command handler".into()))
    }
    fn query(&self, _msg: &Message) -> Call {
        Err(Failure::Fault("missing query handler".into()))
    }
    fn validate_event(&self, _msg: &Message) -> Result<(), String> {
        Err("missing event validator".into())
    }
    fn on_event(&mut self, _event: &Event, _ctx: &mut dyn Context) -> Result<(), String> {
        Err("missing subscriber".into())
    }
    fn on_step(&mut self, _ctx: &mut dyn Context) -> Result<(), String> {
        Err("missing update".into())
    }
    fn export(&self) -> Result<Value, String>;
    fn restore(&mut self, state: Value) -> Result<(), String>;
}
pub type Modules = Vec<Box<dyn Module>>;
