use super::*;
impl Session {
    pub fn snapshot(&mut self) -> Result<Snapshot> {
        self.ready()?;
        let mut modules = BTreeMap::new();
        for id in self.started.clone() {
            let state = self.invoke(&id, "export", self.completed, |m, _| {
                m.export().map_err(Failure::Fault)
            })?;
            let meta = &self.all[&id].meta;
            modules.insert(
                id,
                ModuleState {
                    version: meta.version.into(),
                    state_schema: meta.state_schema,
                    state,
                },
            );
        }
        Ok(Snapshot {
            format_version: 1,
            kernel_api: API,
            completed_step: self.completed,
            profile: self.profile.clone(),
            modules,
            random: self.random.clone(),
            pending_events: self.pending.clone(),
            next_event_seq: self.next,
        })
    }
    /// Always build a candidate. Caller swaps only after this returns Ok.
    pub fn restore(s: Snapshot, modules: Modules) -> Result<Self> {
        let error = |id: &str, reason: &str| Diagnostic {
            operation: "restore".into(),
            attempted_step: s.completed_step.to_string().into(),
            ..invalid(id, "snapshot", reason)
        };
        if s.format_version != 1
            || s.kernel_api != API
            || s.random.algorithm != ALGORITHM
            || s.random.version != 1
        {
            return Err(error("kernel", "format, API or random version mismatch"));
        }
        if !s.modules.keys().eq(s.profile.config.keys())
            || !s.modules.keys().eq(s.random.streams.keys())
        {
            return Err(error("kernel", "inconsistent module/config/stream keys"));
        }
        for m in &modules {
            let meta = m.manifest();
            if !s.modules.get(meta.id).is_some_and(|data| {
                data.version == meta.version && data.state_schema == meta.state_schema
            }) {
                return Err(error(meta.id, "implementation or schema mismatch"));
            }
        }
        if s.next_event_seq <= s.pending_events.len() as u64
            || s.pending_events.len() > s.profile.max_queue as usize
        {
            return Err(error("kernel", "invalid queue length or next sequence"));
        }
        let mut candidate = Self::create(s.profile, modules)?;
        for (id, data) in s.modules {
            candidate.invoke(&id, "restore", s.completed_step, |m, _| {
                m.restore(data.state)
                    .map(|_| Value::Null)
                    .map_err(Failure::Fault)
            })?;
        }
        // Each step drains its entire input, so pending events must form a contiguous suffix.
        let first = s.next_event_seq - s.pending_events.len() as u64;
        for (seq, event) in (first..).zip(&s.pending_events) {
            let msg = &event.message;
            let id = &msg.module_id;
            if seq != event.seq
                || oversized(&msg.payload, &candidate.profile)
                || !candidate
                    .all
                    .get(id)
                    .is_some_and(|e| e.meta.publishes.contains(&(msg.name.as_str(), msg.schema)))
            {
                return Err(error(id, "invalid pending event or sequence"));
            }
            candidate.invoke(id, "validate_event", s.completed_step, |m, _| {
                m.validate_event(msg)
                    .map(|_| Value::Null)
                    .map_err(Failure::Fault)
            })?;
        }
        candidate.random = s.random;
        candidate.pending = s.pending_events;
        candidate.next = s.next_event_seq;
        candidate.completed = s.completed_step;
        Ok(candidate)
    }
}
