use serde_json::{Value, json};
use std::{fs, io::Write, path::Path};
use tauri::async_runtime::Mutex;
use tauri::{Manager, State};
use wgss_kernel::Session;
use wgss_kernel_api::{Message, Snapshot};
use wgss_kernel_lab::{available, create, load, profile};

type Slot = Mutex<Option<Session>>;
type Reply = Result<Value, Value>;
fn error(e: impl std::fmt::Display) -> Value {
    json!({"reason":e.to_string()})
}
fn current(slot: &mut Option<Session>) -> Result<&mut Session, Value> {
    slot.as_mut().ok_or_else(|| error("no session"))
}

// All commands run on Tauri's async runtime and keep the lock through file I/O
// and candidate replacement. Never hold a guard over an await point.
#[tauri::command]
async fn create_session(slot: State<'_, Slot>, observer: bool) -> Reply {
    let mut live = slot.lock().await;
    *live = Some(create(profile(observer)).map_err(|e| json!(e))?);
    Ok(json!("created"))
}
#[tauri::command]
async fn list_modules(slot: State<'_, Slot>) -> Reply {
    let live = slot.lock().await;
    let modules: Vec<_> = available().iter().map(|m| m.manifest()).collect();
    Ok(
        json!({"smoke":smoke(),"available":modules,"session":live.as_ref().map(|s|json!({
        "enabled":s.enabled(),"completed_step":s.completed().to_string(),"fault":s.fault()
        }))}),
    )
}
#[tauri::command]
async fn dispatch(slot: State<'_, Slot>, message: Message) -> Reply {
    Ok(json!(current(&mut *slot.lock().await)?.dispatch(message)))
}
#[tauri::command]
async fn query(slot: State<'_, Slot>, message: Message) -> Reply {
    Ok(json!(current(&mut *slot.lock().await)?.query(message)))
}
#[tauri::command]
async fn step(slot: State<'_, Slot>, count: u32) -> Reply {
    if !(1..=1024).contains(&count) {
        return Err(error("count outside 1..1024"));
    }
    let mut live = slot.lock().await;
    let s = current(&mut live)?;
    for _ in 0..count {
        s.step().map_err(|e| json!(e))?;
    }
    Ok(json!({"completed_step":s.completed().to_string(),"notes":s.notes()}))
}
fn replace(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    write(tmp.as_file_mut())?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
fn path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, Value> {
    Ok(app.path().app_data_dir().map_err(error)?.join(if smoke() {
        "smoke.json"
    } else {
        "session.json"
    }))
}
#[tauri::command]
async fn save_session(app: tauri::AppHandle, slot: State<'_, Slot>) -> Reply {
    let mut live = slot.lock().await;
    let snapshot = current(&mut live)?.snapshot().map_err(|e| json!(e))?;
    let data = serde_json::to_vec(&snapshot).map_err(error)?;
    replace(&path(&app)?, |file| file.write_all(&data)).map_err(error)?;
    Ok(json!("saved"))
}
#[tauri::command]
async fn load_session(app: tauri::AppHandle, slot: State<'_, Slot>) -> Reply {
    let mut live = slot.lock().await;
    let data = fs::read(path(&app)?).map_err(error)?;
    let candidate: Snapshot = serde_json::from_slice(&data).map_err(error)?;
    load(&mut live, candidate).map_err(|e| json!(e))?;
    Ok(json!("loaded"))
}
#[tauri::command]
async fn close_session(slot: State<'_, Slot>) -> Reply {
    *slot.lock().await = None;
    Ok(json!("closed"))
}
fn smoke() -> bool {
    cfg!(debug_assertions) && std::env::var("WGSS_SMOKE").as_deref() == Ok("1")
}
#[tauri::command]
fn smoke_result(app: tauri::AppHandle, passed: bool, report: String) {
    if smoke() {
        println!("IPC smoke {passed}: {report}");
        app.exit(if passed { 0 } else { 1 });
    }
}
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(Slot::default())
        .invoke_handler(tauri::generate_handler![
            create_session,
            list_modules,
            dispatch,
            query,
            step,
            save_session,
            load_session,
            close_session,
            smoke_result
        ])
        .run(tauri::generate_context!())
        .expect("Tauri host failed");
}
#[test]
fn failed_write_keeps_previous_file() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("session.json");
    replace(&p, |f| f.write_all(b"old")).unwrap();
    assert!(
        replace(&p, |f| {
            f.write_all(b"partial")?;
            Err(std::io::Error::other("disk full"))
        })
        .is_err()
    );
    assert_eq!(fs::read(p).unwrap(), b"old");
}
