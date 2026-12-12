use super::*;
pub const ALGORITHM: &str = "fnv1a64-splitmix64";
pub fn seed(id: &str, seed: u64) -> u64 {
    id.bytes().fold(0xcbf29ce484222325 ^ seed, |x, b| {
        (x ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}
fn draw(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}
#[test]
fn vector() {
    let mut x = 0;
    assert_eq!(draw(&mut x), 0xe220a8397b1dcdaf);
    assert_eq!(draw(&mut x), 0x6e789e6aa1b965f4);
    assert_eq!(seed("a", 0), 0xaf63dc4c8601ec8c)
}
pub struct Frame<'a> {
    pub meta: &'a Manifest,
    pub profile: &'a Profile,
    pub stream: &'a mut u64,
    pub pending: &'a mut Vec<Event>,
    pub next: &'a mut u64,
    pub step: u64,
    pub error: Option<String>,
    pub notes: &'a mut Vec<String>,
}
impl Context for Frame<'_> {
    fn step(&self) -> u64 {
        self.step
    }
    fn random(&mut self) -> u64 {
        draw(self.stream)
    }
    fn note(&mut self, text: String) {
        self.notes.push(format!("{}: {text}", self.meta.id))
    }
    fn publish(
        &mut self,
        name: &str,
        schema: u32,
        payload: Value,
    ) -> std::result::Result<(), String> {
        let reason = if !self.meta.publishes.contains(&(name, schema)) {
            "undeclared event"
        } else if self.pending.len() >= self.profile.max_queue as usize {
            "queue limit"
        } else if oversized(&payload, self.profile) {
            "payload limit"
        } else if *self.next == u64::MAX {
            "sequence exhausted"
        } else {
            self.pending.push(Event {
                seq: *self.next,
                message: Message {
                    module_id: self.meta.id.into(),
                    name: name.into(),
                    schema,
                    payload,
                },
            });
            *self.next += 1;
            return Ok(());
        };
        self.error = Some(format!("{name}: {reason}"));
        Err(self.error.clone().unwrap())
    }
}
