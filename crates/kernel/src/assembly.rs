use super::*;
use std::collections::BTreeSet;

fn visit<'a>(
    id: &'a str,
    all: &'a Registry,
    path: &mut Vec<&'a str>,
    order: &mut Vec<String>,
) -> Result<()> {
    if order.iter().any(|x| x == id) {
        return Ok(());
    }
    let cycle = path.contains(&id);
    path.push(id);
    if cycle {
        return Err(invalid(id, "cycle", path.join(" -> ")));
    }
    for &(dep, version) in all[id].meta.requires {
        if all
            .get(dep)
            .is_none_or(|entry| entry.meta.version != version)
        {
            return Err(invalid(
                id,
                "dependency",
                format!("{} -> {dep} requires ={version}", path.join(" -> ")),
            ));
        }
        visit(dep, all, path, order)?;
    }
    path.pop();
    order.push(id.into());
    Ok(())
}
pub fn assemble(modules: Modules, p: &Profile) -> Result<(Registry, Vec<String>)> {
    let mut all = Registry::new();
    for module in modules {
        let meta = module.manifest();
        let id = meta.id;
        if meta.kernel_api != API
            || meta.version.is_empty()
            || meta.state_schema == 0
            || id.split('.').any(str::is_empty)
        {
            return Err(invalid(
                id,
                "manifest",
                "invalid identity or API/schema version",
            ));
        }
        if all.insert(id.into(), Entry { meta, module }).is_some() {
            return Err(invalid(id, "duplicate", id));
        }
    }
    if let Some(id) = all
        .keys()
        .find(|id| !p.config.contains_key(*id))
        .or_else(|| p.config.keys().find(|id| !all.contains_key(*id)))
    {
        return Err(invalid(
            id,
            "profile",
            "configured and supplied modules differ",
        ));
    }
    let mut order = vec![];
    for (id, e) in &all {
        visit(id, &all, &mut vec![], &mut order)?;
        let m = &e.meta;
        for messages in [m.commands, m.queries, m.publishes] {
            let mut unique = BTreeSet::new();
            for &(name, v) in messages {
                if name.is_empty() || v == 0 || !unique.insert(name) {
                    return Err(invalid(id, "declaration", name));
                }
            }
        }
        let mut unique = BTreeSet::new();
        for &(src, name, v) in m.subscribes {
            if !unique.insert((src, name))
                || !all
                    .get(src)
                    .is_some_and(|e| e.meta.publishes.contains(&(name, v)))
            {
                return Err(invalid(id, "subscription", format!("{src}.{name} v{v}")));
            }
        }
    }
    let mut remaining: BTreeSet<_> = all
        .iter()
        .filter(|(_, e)| e.meta.updates)
        .map(|(id, _)| id)
        .collect();
    for id in &p.update_order {
        if !remaining.remove(id) {
            return Err(invalid(id, "update_order", "duplicate or unexpected"));
        }
    }
    if let Some(id) = remaining.first() {
        return Err(invalid(id, "update_order", "missing"));
    }
    Ok((all, order))
}
