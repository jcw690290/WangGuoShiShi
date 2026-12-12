use serde::{Deserialize, Serialize};
use serde_json::{Value, from_value, json};
use wgss_kernel_api::*;
pub const ID: &str = "fixture.counter";
#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct State {
    value: i32,
    sample: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Add {
    amount: i32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Changed {
    value: i32,
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    #[serde(default)]
    test_fault: bool,
}
#[derive(Default)]
pub struct Counter {
    state: State,
    config: Config,
}
impl Module for Counter {
    fn manifest(&self) -> Manifest {
        Manifest {
            id: ID,
            version: env!("CARGO_PKG_VERSION"),
            kernel_api: API,
            state_schema: 1,
            requires: &[],
            commands: &[("add", 1)],
            queries: &[("value", 1)],
            publishes: &[("changed", 1)],
            subscribes: &[],
            updates: true,
        }
    }
    fn init(&mut self, v: &Value, _: &mut dyn Context) -> Result<(), String> {
        self.config = from_value(v.clone()).map_err(|e| e.to_string())?;
        Ok(())
    }
    fn command(&mut self, msg: &Message, c: &mut dyn Context) -> Call {
        let Add { amount } =
            from_value(msg.payload.clone()).map_err(|e| Failure::Rejected(e.to_string()))?;
        let value = self
            .state
            .value
            .checked_add(amount)
            .ok_or_else(|| Failure::Rejected("overflow".into()))?;
        self.state.value = value;
        let data = json!({"value":value});
        c.publish("changed", 1, data.clone())
            .map_err(Failure::Fault)?;
        Ok(data)
    }
    fn validate_event(&self, msg: &Message) -> Result<(), String> {
        let Changed { value } = from_value(msg.payload.clone()).map_err(|e| e.to_string())?;
        let _ = value;
        Ok(())
    }
    fn on_step(&mut self, c: &mut dyn Context) -> Result<(), String> {
        self.state.sample = Some(c.random().to_string());
        if self.config.test_fault {
            return Err("injected test fault".into());
        }
        Ok(())
    }
    fn query(&self, msg: &Message) -> Call {
        if msg.payload != json!({}) {
            return Err(Failure::Rejected("expected {}".into()));
        }
        Ok(json!(self.state))
    }
    fn export(&self) -> Result<Value, String> {
        Ok(json!(self.state))
    }
    fn restore(&mut self, v: Value) -> Result<(), String> {
        let state: State = from_value(v.clone()).map_err(|e| e.to_string())?;
        if json!(state) != v
            || state
                .sample
                .as_ref()
                .is_some_and(|x| x.parse::<u64>().is_err())
        {
            return Err("invalid sample".into());
        }
        self.state = state;
        Ok(())
    }
}
