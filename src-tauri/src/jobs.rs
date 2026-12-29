//! The job queue's runner and the Python panel (0.11.12).
//!
//! Jobs: the rules are the engine's (`datum_core::jobs`: states, order, snapshots); here each job
//! started runs on a thread of its own, its progress sent to the window as `jobs` events (the
//! whole queue, a few times a second) and its end as a `job-done` event. A finished job's model
//! and results are kept until it is removed, so its results can be opened.
//!
//! Python: the person's own Python 3 (found on this computer, never shipped or linked) runs a
//! script with the `datum_mesh` package installed beside the program on its path, the command
//! line's path, and the open model handed over as a file. Its output is sent line by line as
//! `python` events; Stop ends the process.

use super::{file_text, out, small, split_file, CadSt, Out, St, R};
use datum_core::jobs::{self, Cancel, Queue, Snapshot, Source, State as JobState};
use datum_core::model::{self, Model};
use datum_core::Results;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The queue, the finished jobs' models and results, and the running jobs' stop flags.
pub struct Jobs {
    q: Mutex<Queue>,
    kept: Mutex<HashMap<u32, Arc<(Model, Results)>>>,
    flags: Mutex<HashMap<u32, Arc<AtomicBool>>>,
    t0: Instant,
}

impl Default for Jobs {
    fn default() -> Self {
        Jobs { q: Mutex::new(Queue::default()), kept: Mutex::default(), flags: Mutex::default(), t0: Instant::now() }
    }
}

impl Jobs {
    fn now(&self) -> f64 {
        self.t0.elapsed().as_secs_f64()
    }
    fn view(&self) -> serde_json::Value {
        let mut q = lock(&self.q);
        q.tick(self.now());
        serde_json::to_value(&*q).unwrap_or_default()
    }
}

fn send(app: &AppHandle) {
    let _ = app.emit("jobs", app.state::<Jobs>().view());
}

#[derive(Clone, Serialize)]
struct Ended {
    id: u32,
    name: String,
    #[serde(flatten)]
    state: JobState,
    seconds: Option<f64>,
}

/// Start what the queue lets start, each job on its own thread.
fn pump(app: &AppHandle) {
    let js = app.state::<Jobs>();
    let started = lock(&js.q).start_next(js.now());
    for (id, snap) in started {
        let flag = Arc::new(AtomicBool::new(false));
        lock(&js.flags).insert(id, flag.clone());
        let app = app.clone();
        std::thread::spawn(move || {
            let a2 = app.clone();
            let last = std::cell::Cell::new(Instant::now());
            let sink = move |e: &datum_core::progress::Event| {
                if let Some(p) = jobs::progress_of(e) {
                    if last.get().elapsed() >= Duration::from_millis(250) {
                        last.set(Instant::now());
                        let js = a2.state::<Jobs>();
                        lock(&js.q).progress(id, Some(p), js.now());
                        send(&a2);
                    }
                }
            };
            let r = datum_core::progress::watch(sink, flag, || jobs::solve(&snap));
            let js = app.state::<Jobs>();
            let ended = {
                let mut q = lock(&js.q);
                q.finish(id, js.now(), r.as_ref().map(jobs::brief).map_err(Clone::clone)).map(|j| Ended { id, name: j.name.clone(), state: j.state.clone(), seconds: j.seconds })
            };
            if let (Ok(res), Ok(Ended { state: JobState::Done, .. })) = (r, &ended) {
                lock(&js.kept).insert(id, Arc::new((snap.model, res)));
            }
            lock(&js.flags).remove(&id);
            if let Ok(e) = ended {
                let _ = app.emit("job-done", e);
            }
            send(&app);
            pump(&app);
        });
    }
    send(app);
}

/// The queue as it is: every job (state, progress, time, brief) and how many run at once.
#[tauri::command]
pub fn jobs_state(js: State<Jobs>) -> serde_json::Value {
    js.view()
}

/// Queue the design as it is now (a snapshot): solved under `which`, or one job for each load
/// case (`each: "case"`) or each combination (`each: "combo"`).
#[tauri::command]
pub fn jobs_add(app: AppHandle, st: State<St>, which: Option<datum_core::cases::Which>, each: Option<String>) -> R<serde_json::Value> {
    use datum_core::cases::Which;
    let m = st.lock().doc.m.clone();
    let base = if m.name.trim().is_empty() { "Design".to_string() } else { m.name.trim().to_string() };
    let list: Vec<(String, Option<Which>)> = match each.as_deref() {
        Some("case") => m.cases.iter().map(|c| (format!("{base} · {}", c.name), Some(Which::Case { id: c.id }))).collect(),
        Some("combo") => m.combos.iter().map(|c| (format!("{base} · {}", c.name), Some(Which::Combo { id: c.id }))).collect(),
        _ => vec![(base.clone(), which)],
    };
    if list.is_empty() {
        return Err(format!("“{base}” has no {}.", if each.as_deref() == Some("case") { "load cases" } else { "combinations" }));
    }
    {
        let js = app.state::<Jobs>();
        let mut q = lock(&js.q);
        for (name, w) in list {
            let src = if w.is_some() && each.is_some() { Source::Variant { edits: 0 } } else { Source::Design };
            q.add(&name, src, Ok(Snapshot::of(&m, w)));
        }
    }
    pump(&app);
    Ok(app.state::<Jobs>().view())
}

/// Queue .dmesh files (picked, or given): each read now; one that will not open is a failed job.
#[tauri::command]
pub async fn jobs_add_files(app: AppHandle, paths: Option<Vec<String>>) -> R<serde_json::Value> {
    let paths: Vec<PathBuf> = match paths {
        Some(p) => p.into_iter().map(PathBuf::from).collect(),
        None => app.dialog().file().add_filter("Datum Mesh model", &["dmesh"]).blocking_pick_files().unwrap_or_default().into_iter().filter_map(|f| f.into_path().ok()).collect(),
    };
    {
        let js = app.state::<Jobs>();
        let mut q = lock(&js.q);
        for p in &paths {
            let name = p.file_stem().map_or(p.display().to_string(), |s| s.to_string_lossy().into_owned());
            let snap = std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display())).and_then(|t| model::from_json(&split_file(&t).0).map_err(|e| format!("{}: {e}", p.display()))).map(|(m, _)| Snapshot::of(&m, None));
            q.add(&name, Source::File { path: p.display().to_string() }, snap);
        }
    }
    pump(&app);
    Ok(app.state::<Jobs>().view())
}

/// Cancel a job: one waiting never runs; one running ends at its next increment or time step.
#[tauri::command]
pub fn jobs_cancel(app: AppHandle, id: u32) -> R<serde_json::Value> {
    let js = app.state::<Jobs>();
    if lock(&js.q).cancel(id)? == Cancel::Stop {
        if let Some(f) = lock(&js.flags).get(&id) {
            f.store(true, Ordering::SeqCst);
        }
    }
    Ok(js.view())
}

/// Take a job out (and its results), or with no id every finished job.
#[tauri::command]
pub fn jobs_remove(js: State<Jobs>, id: Option<u32>) -> R<serde_json::Value> {
    let gone = match id {
        Some(id) => lock(&js.q).remove(id).map(|_| vec![id])?,
        None => lock(&js.q).clear_finished(),
    };
    let mut k = lock(&js.kept);
    for g in gone {
        k.remove(&g);
    }
    drop(k);
    Ok(js.view())
}

/// Move a waiting job `by` places (negative: sooner).
#[tauri::command]
pub fn jobs_move(js: State<Jobs>, id: u32, by: i32) -> R<serde_json::Value> {
    lock(&js.q).shift(id, by)?;
    Ok(js.view())
}

/// How many jobs run at once (1 to 16).
#[tauri::command]
pub fn jobs_limit(app: AppHandle, n: usize) -> R<serde_json::Value> {
    lock(&app.state::<Jobs>().q).set_limit(n)?;
    pump(&app);
    Ok(app.state::<Jobs>().view())
}

fn kept(js: &Jobs, id: u32) -> R<Arc<(Model, Results)>> {
    lock(&js.kept).get(&id).cloned().ok_or_else(|| "That job has no results (it has not finished, or was removed).".to_string())
}

/// Whether opening a job's results would replace the open model (it is not the job's own).
#[tauri::command]
pub fn job_differs(js: State<Jobs>, st: State<St>, id: u32) -> R<bool> {
    Ok(kept(&js, id)?.0 != st.lock().doc.m)
}

/// Make the job's model the open one (not saved: Save asks where; a file's geometry comes with it).
#[tauri::command]
pub fn job_load(js: State<Jobs>, st: State<St>, cad: State<CadSt>, id: u32) -> R<Out> {
    let k = kept(&js, id)?;
    let src = lock(&js.q).get(id).map(|j| j.source.clone());
    let geometry = match src {
        Some(Source::File { path }) => std::fs::read_to_string(&path).ok().and_then(|t| split_file(&t).1),
        _ => None,
    };
    *cad.lock() = geometry.unwrap_or_default();
    let mut a = st.lock();
    a.doc = datum_core::doc::Doc::new(k.0.clone());
    a.doc.dirty = true;
    Ok(out(&a))
}

/// A finished job's results, as a solve sends them (and kept for Results › Export).
#[tauri::command]
pub fn job_results(js: State<Jobs>, st: State<St>, id: u32) -> R<serde_json::Value> {
    let k = kept(&js, id)?;
    let v = small(&k.1);
    st.lock().last = Some(Box::new((k.0.clone(), k.1.clone())));
    Ok(v)
}

/// Start the queue's runner (the window calls jobs_* commands; this only makes the state).
pub fn manage(app: &AppHandle) {
    app.manage(Jobs::default());
}

// ---------------------------------------------------------------- Python

/// The `datum_mesh` package: installed beside the program (`python/`), or this repository's.
fn package_dir() -> Option<PathBuf> {
    let d = std::env::current_exe().ok()?.parent()?.to_path_buf();
    [d.join("python"), d.join("resources").join("python"), Path::new(env!("CARGO_MANIFEST_DIR")).join("../python")].into_iter().find(|p| p.join("datum_mesh").join("__init__.py").exists())
}

/// The person's Python 3: `DATUM_PYTHON`, then the launcher (Windows), `python3`, `python`.
fn find_python() -> Option<(String, Vec<String>, String)> {
    let mut tries: Vec<(String, Vec<String>)> = vec![];
    if let Ok(p) = std::env::var("DATUM_PYTHON") {
        tries.push((p, vec![]));
    }
    if cfg!(windows) {
        tries.push(("py".into(), vec!["-3".into()]));
    }
    tries.push(("python3".into(), vec![]));
    tries.push(("python".into(), vec![]));
    tries.into_iter().find_map(|(p, a)| {
        let o = quiet(std::process::Command::new(&p).args(&a).arg("--version")).output().ok()?;
        let v = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)).trim().to_string();
        (o.status.success() && v.starts_with("Python 3")).then_some((p, a, v))
    })
}

/// No console window flashing up on Windows.
fn quiet(c: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

#[derive(Serialize)]
pub struct PyInfo {
    python: Option<String>,
    version: Option<String>,
    package: Option<String>,
    cli: Option<String>,
}

/// What the Python panel can use on this computer.
#[tauri::command]
pub async fn python_info() -> PyInfo {
    let py = tauri::async_runtime::spawn_blocking(find_python).await.ok().flatten();
    PyInfo { python: py.as_ref().map(|p| p.0.clone()), version: py.map(|p| p.2), package: package_dir().map(|p| p.display().to_string()), cli: super::cli_path() }
}

/// The examples shipped with the package: (file name, text).
#[tauri::command]
pub fn python_examples() -> Vec<(String, String)> {
    let Some(d) = package_dir() else { return vec![] };
    let mut v: Vec<(String, String)> = std::fs::read_dir(d.join("examples")).into_iter().flatten().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "py")).filter_map(|p| Some((p.file_name()?.to_string_lossy().into_owned(), std::fs::read_to_string(&p).ok()?))).collect();
    v.sort();
    v
}

static CHILD: Mutex<Option<Arc<Mutex<std::process::Child>>>> = Mutex::new(None);

#[derive(Clone, Serialize)]
struct Line {
    text: String,
    err: bool,
}

#[derive(Serialize)]
pub struct PyEnd {
    code: Option<i32>,
    seconds: f64,
    stopped: bool,
}

/// Run the person's script with their Python: output line by line as `python` events; the open
/// model handed over as a file (`DATUM_MESH_MODEL`), never changed by the script.
#[tauri::command]
pub async fn python_run(app: AppHandle, st: State<'_, St>, cad: State<'_, CadSt>, code: String) -> R<PyEnd> {
    if lock(&CHILD).is_some() {
        return Err("A script is already running: stop it first.".into());
    }
    let (py, pre, _) = tauri::async_runtime::spawn_blocking(find_python).await.ok().flatten().ok_or("No Python 3 was found on this computer. Install Python 3 (python.org), then open this panel again; Datum Mesh uses your own Python and ships none.")?;
    let pkg = package_dir().ok_or("The datum_mesh package is not installed beside the program.")?;
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?.join("python");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (script, model) = (dir.join("console.py"), dir.join("open-model.dmesh"));
    std::fs::write(&script, code).map_err(|e| format!("Could not write the script: {e}"))?;
    let (text, cwd) = {
        let a = st.lock();
        (file_text(&a, &cad.lock()), a.doc.path.as_deref().and_then(|p| Path::new(p).parent().map(Path::to_path_buf)).unwrap_or(dir.clone()))
    };
    std::fs::write(&model, text).map_err(|e| format!("Could not hand the model over: {e}"))?;
    let sep = if cfg!(windows) { ";" } else { ":" };
    let path = match std::env::var("PYTHONPATH") {
        Ok(p) if !p.is_empty() => format!("{}{sep}{p}", pkg.display()),
        _ => pkg.display().to_string(),
    };
    let mut cmd = std::process::Command::new(&py);
    cmd.args(&pre).arg("-u").arg(&script).current_dir(&cwd).env("PYTHONPATH", path).env("PYTHONIOENCODING", "utf-8").env("DATUM_MESH_MODEL", &model);
    if let Some(c) = super::cli_path() {
        cmd.env("DATUM_MESH_CLI", c);
    }
    let mut child = quiet(cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped())).spawn().map_err(|e| format!("Could not start {py}: {e}"))?;
    let t0 = Instant::now();
    let readers: Vec<_> = [(child.stdout.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>), false), (child.stderr.take().map(|s| Box::new(s) as Box<dyn std::io::Read + Send>), true)]
        .into_iter()
        .filter_map(|(s, err)| s.map(|s| (s, err)))
        .map(|(s, err)| {
            let app = app.clone();
            std::thread::spawn(move || {
                use std::io::BufRead;
                for line in std::io::BufReader::new(s).lines() {
                    let Ok(text) = line else { break };
                    let _ = app.emit("python", Line { text, err });
                }
            })
        })
        .collect();
    let child = Arc::new(Mutex::new(child));
    *lock(&CHILD) = Some(child.clone());
    let status = tauri::async_runtime::spawn_blocking(move || loop {
        if let Ok(Some(s)) = lock(&child).try_wait() {
            return Some(s);
        }
        std::thread::sleep(Duration::from_millis(40));
    })
    .await
    .ok()
    .flatten();
    for r in readers {
        let _ = r.join();
    }
    let stopped = lock(&CHILD).take().is_none();
    Ok(PyEnd { code: status.and_then(|s| s.code()), seconds: t0.elapsed().as_secs_f64(), stopped })
}

/// Stop the script running (its process is ended).
#[tauri::command]
pub fn python_stop() -> bool {
    match lock(&CHILD).take() {
        Some(c) => lock(&c).kill().is_ok(),
        None => false,
    }
}
