//! Pass the exact opening slice through the current ABI, budget and file path.
use anyhow::{Result, anyhow, ensure};
use serde_json::{Value, json};
use std::{path::Path, process::Command, time::Instant};
use wgss_kernel_api::Outcome;
use wgss_kernel_lab::{checkpoint, message, profile};
use wgss_wasm::{Catalog, Versions};

fn opening_data(base: &Path) -> Result<Vec<Value>> {
    let js = Command::new("node")
        .arg(base.join("regions.mjs"))
        .arg("--emit")
        .output()?;
    ensure!(
        js.status.success(),
        "{}",
        String::from_utf8_lossy(&js.stderr)
    );
    let states: Vec<Value> = serde_json::from_slice(&js.stdout)?;
    assert_eq!(states.len(), 17);
    Ok(states)
}

#[test]
#[ignore = "requires Node 24 and the SDK region probes"]
fn opening_regions() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let states = opening_data(base)?;
    let dir = tempfile::tempdir()?;
    let mut catalog = Catalog::open(&dir.path().join("plugins"), vec![])?;
    let mut p = profile(false);
    p.config.clear();
    p.update_order.clear();
    p.seed = 1913;
    let mut versions = Versions::new();
    for i in 0..states.len() {
        let id = format!("probe.r{i:02}");
        let package = base.join(format!("../../sdk/dist/{id}.wgss-plugin"));
        catalog.install(&std::fs::read(package)?)?;
        p.config.insert(id.clone(), json!({}));
        versions.insert(id, "1.1.0".into());
    }
    let mut snapshot = catalog
        .create(p, &versions)?
        .snapshot()
        .map_err(|d| anyhow!("{d:?}"))?;
    for (module, data) in snapshot.modules.values_mut().zip(states) {
        module.state["state"] = data;
    }
    let mut runtime = catalog.restore(snapshot.clone())?;
    let path = dir.path().join("opening.json");
    let start = Instant::now();
    checkpoint::save(&mut runtime, &path)?;
    let saved = start.elapsed();
    let start = Instant::now();
    let mut loaded = checkpoint::load(&catalog, &path)?;
    let elapsed = start.elapsed();
    assert_eq!(loaded.snapshot().unwrap(), snapshot);
    let mut total = 0;
    for (id, module) in &snapshot.modules {
        let rows = module.state["state"]["rows"].as_array().unwrap();
        let n: u64 = rows.iter().filter_map(|r| r[1].as_u64()).sum();
        total += rows.len();
        assert_eq!(
            loaded.query(message(id, "count", json!({}))),
            Outcome::Applied(json!([rows.len(), n]))
        );
    }
    assert_eq!(total, 660);
    println!(
        "bytes={} save={saved:?} load={elapsed:?} usage={}",
        path.metadata()?.len(),
        json!(loaded.usage())
    );
    // Compare full post-edit snapshots with a host-side oracle. Every dispatch
    // has its own operation budget; a burst is not one shared-budget callback.
    let edits: Vec<_> = snapshot
        .modules
        .iter()
        .map(|(id, module)| {
            let rows = module.state["state"]["rows"].as_array().unwrap();
            (
                id.clone(),
                rows.iter().position(|row| row[1].is_u64()).unwrap(),
            )
        })
        .collect();
    for width in [1, 17] {
        let mut times = Vec::new();
        for round in 0..17 {
            let start = Instant::now();
            for offset in 0..width {
                let (id, index) = &edits[(round + offset) % edits.len()];
                assert_eq!(
                    loaded.dispatch(message(id, "touch", json!(index))),
                    Outcome::Applied(Value::Null)
                );
                let cell =
                    &mut snapshot.modules.get_mut(id).unwrap().state["state"]["rows"][*index][1];
                *cell = json!(cell.as_u64().unwrap() + 1);
            }
            loaded.step().unwrap();
            snapshot.completed_step += 1;
            times.push(start.elapsed());
        }
        times.sort();
        assert_eq!(loaded.snapshot().unwrap(), snapshot);
        checkpoint::save(&mut loaded, &path)?;
        loaded = checkpoint::load(&catalog, &path)?;
        assert_eq!(loaded.snapshot().unwrap(), snapshot);
        println!("width={width} median={:?} max={:?}", times[8], times[16]);
    }
    Ok(())
}

#[test]
#[ignore = "requires Node 24 and the SDK region probes"]
fn shared_monthly_budget() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let states = opening_data(base)?;
    let dir = tempfile::tempdir()?;
    let mut catalog = Catalog::open(&dir.path().join("plugins"), vec![])?;
    let mut p = profile(false);
    p.config.clear();
    p.update_order.clear();
    p.seed = 1913;
    let mut versions = Versions::new();
    let mut data = std::collections::BTreeMap::new();
    for (i, region) in states.iter().enumerate() {
        let id = format!("probe.active{i:02}");
        p.update_order.push(id.clone());
        let cells: Vec<_> = region["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row[1].clone())
            .collect();
        data.insert(id, json!({"cells":cells,"history":[]}));
    }
    for (i, pair) in states.chunks(2).enumerate() {
        data.insert(format!("probe.base{i:02}"), json!({"base":pair}));
    }
    for id in data.keys() {
        catalog.install(&std::fs::read(
            base.join(format!("../../sdk/dist/{id}.wgss-plugin")),
        )?)?;
        p.config.insert(id.clone(), json!({}));
        versions.insert(id.clone(), "1.0.0".into());
    }
    let mut expected = catalog.create(p, &versions)?.snapshot().unwrap();
    for (id, state) in data {
        expected.modules.get_mut(&id).unwrap().state["state"] = state;
    }
    let path = dir.path().join("shared.json");
    // Under draft2 the former negative control fits: attach the full opening to every active module.
    let mut dense = expected.clone();
    dense.modules.retain(|id, _| id.starts_with("probe.active"));
    dense
        .profile
        .config
        .retain(|id, _| dense.modules.contains_key(id));
    dense
        .random
        .streams
        .retain(|id, _| dense.modules.contains_key(id));
    for (module, region) in dense.modules.values_mut().zip(&states) {
        module.state["state"]["base"] = json!([region]);
    }
    let mut full = catalog.restore(dense)?;
    assert_eq!(full.step().unwrap(), 1);
    println!("dense usage={}", json!(full.usage()));
    assert!(full.usage().peak_fuel > 100_000_000);
    assert!(full.usage().peak_fuel <= 300_000_000);
    full.snapshot().unwrap();
    let mut live = catalog.restore(expected.clone())?;
    let mut times = Vec::new();
    let mut sizes = Vec::new();
    let mut peak_fuel = 0;
    for month in 1..=1200_u64 {
        let before = live.usage().callbacks;
        let start = Instant::now();
        assert_eq!(live.step().unwrap(), month);
        times.push(start.elapsed());
        // One update and one state validation per active module.
        assert_eq!(live.usage().callbacks - before, 34);
        peak_fuel = peak_fuel.max(live.usage().peak_fuel);
        if month % 120 == 0 || month == 12 {
            expected.completed_step = month;
            for (id, region) in expected.profile.update_order.iter().zip(&states) {
                let cells: Vec<_> = region["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|row| row[1].as_u64().map(|v| v + month))
                    .collect();
                let history: Vec<_> = (month - 11..=month).map(|n| n.to_string()).collect();
                expected.modules.get_mut(id).unwrap().state["state"] =
                    json!({"cells":cells,"history":history});
            }
            assert_eq!(live.snapshot().unwrap(), expected);
            checkpoint::save(&mut live, &path)?;
            sizes.push(path.metadata()?.len());
            live = checkpoint::load(&catalog, &path)?;
            assert_eq!(live.snapshot().unwrap(), expected);
        }
    }
    times.sort();
    println!(
        "monthly p95={:?} sizes={sizes:?} peak_including_restore={peak_fuel}",
        times[1139]
    );
    assert!(sizes.iter().max().unwrap() - sizes[0] < 4096);
    Ok(())
}
