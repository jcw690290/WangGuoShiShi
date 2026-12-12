use serde::{Deserialize, Serialize};
use serde_json::{Value, from_value, json};
use wgss_kernel_api::*;
pub const ID: &str = "fixture.observer";
const SOURCE: &str = "fixture.counter";
#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Observer {
    changes: Vec<Record>,
    confirmations: Vec<String>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    seq: String,
    value: i32,
    step: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Changed {
    value: i32,
}
impl Module for Observer {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: ID,
            version: env!("CARGO_PKG_VERSION"),
            kernel_api: API,
            state_schema: 1,
            requires: &[(SOURCE, "0.1.0")],
            commands: &[],
            queries: &[("summary", 1)],
            publishes: &[("observed", 1)],
            subscribes: &[(SOURCE, "changed", 1), (ID, "observed", 1)],
            updates: false,
        }
    }
    fn init(&mut self, v: &Value, _: &mut dyn Context) -> Result<(), String> {
        if v != &json!({}) {
            return Err("expected {}".into());
        }
        Ok(())
    }
    fn validate_event(&self, msg: &Message) -> Result<(), String> {
        if msg.payload != json!({}) {
            return Err("expected {}".into());
        }
        Ok(())
    }
    fn on_event(&mut self, e: &Event, c: &mut dyn Context) -> Result<(), String> {
        let step = c.step().to_string();
        if e.message.module_id == SOURCE {
            let Changed { value } =
                from_value(e.message.payload.clone()).map_err(|e| e.to_string())?;
            self.changes.push(Record {
                seq: e.seq.to_string(),
                step,
                value,
            });
            c.publish("observed", 1, json!({}))?
        } else {
            self.confirmations.push(step)
        }
        Ok(())
    }
    fn query(&self, msg: &Message) -> Call {
        if msg.payload != json!({}) {
            return Err(Failure::Rejected("expected {}".into()));
        }
        Ok(json!(self))
    }
    fn export(&self) -> Result<Value, String> {
        Ok(json!(self))
    }
    fn restore(&mut self, v: Value) -> Result<(), String> {
        let state: Self = from_value(v).map_err(|e| e.to_string())?;
        let positive = |s: &String| s.parse::<u64>().is_ok_and(|n| n > 0);
        if !state
            .changes
            .iter()
            .all(|r| positive(&r.seq) && positive(&r.step))
            || !state.confirmations.iter().all(positive)
            || state.confirmations.len() > state.changes.len()
        {
            return Err("invalid observation history".into());
        }
        *self = state;
        Ok(())
    }
}
