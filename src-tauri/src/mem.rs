//! 0.11.14: how much memory Datum Mesh uses, for the status bar: the program and every process it
//! started (the window's browser processes, Gmsh meshing, the Python panel's Python), with the share
//! of Gmsh and Python and the most seen this run. Solver jobs run as threads inside the program.
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

static SYS: Mutex<Option<System>> = Mutex::new(None);
static PEAK: AtomicU64 = AtomicU64::new(0);

/// What a process is, for the tooltip's shares.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Other,
    Gmsh,
    Python,
}

/// The kind of a process from its name.
pub fn kind_of(name: &str) -> Kind {
    let n = name.to_lowercase();
    if n.contains("gmsh") {
        Kind::Gmsh
    } else if n.contains("python") {
        Kind::Python
    } else {
        Kind::Other
    }
}

/// The memory of `root` and every process under it (by parent): (total, Gmsh, Python).
/// `procs`: (pid, parent, bytes, kind).
pub fn tree(procs: &[(u32, Option<u32>, u64, Kind)], root: u32) -> (u64, u64, u64) {
    let (mut total, mut gmsh, mut python) = (0, 0, 0);
    let (mut todo, mut seen) = (vec![root], std::collections::HashSet::new());
    while let Some(p) = todo.pop() {
        if !seen.insert(p) {
            continue;
        }
        for &(pid, parent, bytes, kind) in procs {
            if pid == p {
                total += bytes;
                match kind {
                    Kind::Gmsh => gmsh += bytes,
                    Kind::Python => python += bytes,
                    Kind::Other => {}
                }
            }
            if parent == Some(p) {
                todo.push(pid);
            }
        }
    }
    (total, gmsh, python)
}

/// The memory in use now, in bytes: `{ total, gmsh, python, peak }`, or null where the system gives
/// no process list (the status bar then shows nothing).
#[tauri::command]
pub fn memory() -> Value {
    let mut g = SYS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if g.is_none() {
        *g = System::new().ok();
    }
    let Some(s) = g.as_mut() else { return json!(null) };
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing().with_memory());
    // On Linux the list holds each thread too, with its process's memory: counted once, by its process.
    let procs: Vec<_> = s.processes().iter().filter(|(_, p)| p.thread_kind().is_none()).map(|(pid, p)| (pid.as_u32(), p.parent().map(|q| q.as_u32()), p.memory(), kind_of(&p.name().to_string_lossy()))).collect();
    let (total, gmsh, python) = tree(&procs, std::process::id());
    let peak = PEAK.fetch_max(total, Ordering::Relaxed).max(total);
    json!({ "total": total, "gmsh": gmsh, "python": python, "peak": peak })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_the_program_and_what_it_started() {
        use Kind::*;
        // the program (1) started a browser process (2, which started 3), Gmsh (4) and Python (7);
        // 5 is another program with its own Python (6)
        let p = [(1, None, 100, Other), (2, Some(1), 50, Other), (3, Some(2), 25, Other), (4, Some(1), 200, Gmsh), (7, Some(1), 30, Python), (5, None, 999, Other), (6, Some(5), 7, Python)];
        assert_eq!(tree(&p, 1), (405, 200, 30));
        assert_eq!(tree(&p, 2), (75, 0, 0));
        // a loop in the parents (a reused id) is counted once
        assert_eq!(tree(&[(1, Some(2), 10, Other), (2, Some(1), 20, Other)], 1), (30, 0, 0));
        assert_eq!(kind_of("gmsh.exe"), Gmsh);
        assert_eq!(kind_of("Python3.12"), Python);
        assert_eq!(kind_of("msedgewebview2.exe"), Other);
    }

    #[test]
    fn reads_this_process_once_whatever_its_threads() {
        // 0.11.14: on Linux each thread was counted as a process of its own with the whole
        // program's memory, so the status bar showed 10 GB for a program using 400 MB.
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let threads: Vec<_> = (0..6).map(|_| { let s = stop.clone(); std::thread::spawn(move || while !s.load(Ordering::Relaxed) { std::thread::sleep(std::time::Duration::from_millis(5)) }) }).collect();
        let v = memory();
        let mut sys = System::new().expect("a process list");
        let me = sysinfo::Pid::from_u32(std::process::id());
        sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[me]), true, ProcessRefreshKind::nothing().with_memory());
        let own = sys.process(me).map(|p| p.memory()).unwrap_or(0);
        stop.store(true, Ordering::Relaxed);
        threads.into_iter().for_each(|t| t.join().unwrap());
        let total = v["total"].as_u64().unwrap_or(0);
        assert!(total > 0 && v["peak"].as_u64() >= v["total"].as_u64());
        assert!(total < own * 3 / 2 + (64 << 20), "{total} counted for a program of {own} bytes");
    }
}
