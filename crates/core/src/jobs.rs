//! The job queue (0.11.12): analyses queued and run one after another, or a few at once, while the
//! person keeps working. This module holds the rules only (pure, no threads, no files, no clock):
//! which states a job has and how it moves between them, the order jobs start in, what a
//! snapshot holds, and the short summary kept with a finished job. The shell runs the jobs (one
//! thread each, `src-tauri/src/jobs.rs`) and the command line runs them in turn (`batch`); both
//! drive this queue, so the window and the command line follow the same rules.
//!
//! A snapshot is the model as it was when the job was queued (the whole analysis model: geometry
//! as meshed, materials, supports, loads, steps and settings) and the load case or combination to
//! solve. Edits made after queueing never reach it; a job queued from a file reads the file when
//! it is queued. Times are given by the caller in seconds from any fixed start.

use crate::cases::Which;
use crate::doc::{Doc, Op};
use crate::model::Model;
use crate::progress::Event;
use serde::Serialize;

/// Where a job's model came from.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "from", rename_all = "snake_case")]
pub enum Source {
    /// The design open in the window when the job was queued.
    Design,
    /// A .dmesh file, read when the job was queued.
    File { path: String },
    /// The design with edits of its own (a variant), or solved under one case or combination.
    Variant { edits: usize },
}

/// A job's state. Queued → Running → Done, Failed or Cancelled; Queued → Cancelled.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum State {
    Queued,
    /// `progress`: 0 to 1 once the solve says how far it is; `stopping`: cancel was asked.
    Running { progress: Option<f64>, stopping: bool },
    Done,
    Failed { why: String },
    Cancelled,
}

/// What a job solves: the model as it was queued, and the load case or combination.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub model: Model,
    pub which: Option<Which>,
}

impl Snapshot {
    pub fn of(m: &Model, which: Option<Which>) -> Self {
        Snapshot { model: m.clone(), which }
    }
    /// A variant: the model with `ops` applied to a copy (all or nothing; the model given is never
    /// changed). An edit that fails names itself.
    pub fn variant(m: &Model, which: Option<Which>, ops: Vec<Op>) -> Result<Self, String> {
        let mut d = Doc::new(m.clone());
        for (k, op) in ops.into_iter().enumerate() {
            d.apply(op).map_err(|e| format!("Edit {} of the variant: {e}", k + 1))?;
        }
        Ok(Snapshot { model: d.m, which })
    }
}

/// The few numbers kept with a finished job, for the queue's table (SI units).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Brief {
    pub kind: String,
    /// The largest movement of any node (m), when the results have movements.
    pub largest_movement: Option<f64>,
    /// The out-of-balance share of the loads (or heat) after the solve.
    pub imbalance: Option<f64>,
    pub equations: Option<u64>,
    pub warnings: usize,
}

/// The brief of a solve's results.
pub fn brief(r: &crate::Results) -> Brief {
    let v = serde_json::to_value(r).unwrap_or_default();
    let kind = v["kind"].as_str().unwrap_or("").to_string();
    // A 2D frame's and a part's movements are (ux, uy) and a turn; 3D ones (ux, uy, uz).
    let n = if matches!(kind.as_str(), "frame" | "plane") { 2 } else { 3 };
    let largest_movement = v["disp"].as_array().map(|d| d.iter().filter_map(|p| p.as_array()).map(|p| p.iter().take(n).filter_map(|x| x.as_f64()).map(|x| x * x).sum::<f64>().sqrt()).fold(0.0, f64::max));
    Brief { kind, largest_movement, imbalance: v["imbalance"].as_f64(), equations: v["stats"]["equations"].as_u64(), warnings: v["warnings"].as_array().map_or(0, Vec::len) }
}

/// How far a solve is (0 to 1) after this event, when the event says.
pub fn progress_of(e: &Event) -> Option<f64> {
    match e {
        Event::Converged { lambda, .. } => Some(lambda.clamp(0.0, 1.0)),
        Event::Time { t, of, .. } if *of > 0.0 => Some((t / of).clamp(0.0, 1.0)),
        _ => None,
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Job {
    pub id: u32,
    pub name: String,
    pub source: Source,
    pub which: Option<Which>,
    #[serde(flatten)]
    pub state: State,
    /// Seconds it ran (so far, while running), once started.
    pub seconds: Option<f64>,
    pub brief: Option<Brief>,
    #[serde(skip)]
    started: Option<f64>,
    #[serde(skip)]
    snapshot: Option<Box<Snapshot>>,
}

impl Job {
    pub fn finished(&self) -> bool {
        matches!(self.state, State::Done | State::Failed { .. } | State::Cancelled)
    }
    pub fn running(&self) -> bool {
        matches!(self.state, State::Running { .. })
    }
}

/// What cancelling did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cancel {
    /// The job had not started: it is cancelled and will never run.
    Dropped,
    /// The job is running: the runner must stop it (the solve's flag); it ends Cancelled.
    Stop,
}

/// The most jobs that may run at once.
pub const MOST_AT_ONCE: usize = 16;

/// The queue: jobs in the order they were queued (and moved), and how many may run at once.
#[derive(Clone, Debug, Serialize)]
pub struct Queue {
    pub jobs: Vec<Job>,
    /// Jobs that may run at once (1 by default).
    pub limit: usize,
    #[serde(skip)]
    next: u32,
}

impl Default for Queue {
    fn default() -> Self {
        Queue { jobs: vec![], limit: 1, next: 1 }
    }
}

impl Queue {
    fn find(&mut self, id: u32) -> Result<&mut Job, String> {
        self.jobs.iter_mut().find(|j| j.id == id).ok_or(format!("There is no job {id} in the queue."))
    }
    pub fn get(&self, id: u32) -> Option<&Job> {
        self.jobs.iter().find(|j| j.id == id)
    }

    /// Queue a job. A snapshot that could not be made (a file that would not open, a variant's
    /// edit refused) gives a job that has failed with the reason, so the rest still run.
    pub fn add(&mut self, name: &str, source: Source, snap: Result<Snapshot, String>) -> u32 {
        let id = self.next;
        self.next += 1;
        let name = if name.trim().is_empty() { format!("Job {id}") } else { name.trim().to_string() };
        let (state, which, snapshot) = match snap {
            Ok(s) => (State::Queued, s.which, Some(Box::new(s))),
            Err(why) => (State::Failed { why }, None, None),
        };
        self.jobs.push(Job { id, name, source, which, state, seconds: None, brief: None, started: None, snapshot });
        id
    }

    pub fn set_limit(&mut self, n: usize) -> Result<(), String> {
        if !(1..=MOST_AT_ONCE).contains(&n) {
            return Err(format!("Jobs at once: 1 to {MOST_AT_ONCE}."));
        }
        self.limit = n;
        Ok(())
    }

    pub fn running(&self) -> usize {
        self.jobs.iter().filter(|j| j.running()).count()
    }

    /// Start the queued jobs that fit under the limit, first in the list first: each is marked
    /// running at `now` and its snapshot handed to the runner (the queue keeps no copy).
    pub fn start_next(&mut self, now: f64) -> Vec<(u32, Box<Snapshot>)> {
        let mut free = self.limit.saturating_sub(self.running());
        let mut out = vec![];
        for j in self.jobs.iter_mut() {
            if free == 0 {
                break;
            }
            if j.state == State::Queued {
                if let Some(s) = j.snapshot.take() {
                    j.state = State::Running { progress: None, stopping: false };
                    j.started = Some(now);
                    j.seconds = Some(0.0);
                    out.push((j.id, s));
                    free -= 1;
                }
            }
        }
        out
    }

    /// A running job's progress (0 to 1) and time so far.
    pub fn progress(&mut self, id: u32, p: Option<f64>, now: f64) {
        if let Ok(j) = self.find(id) {
            if let State::Running { progress, .. } = &mut j.state {
                if p.is_some() {
                    *progress = p;
                }
                j.seconds = j.started.map(|t| (now - t).max(0.0));
            }
        }
    }

    /// Every running job's time so far.
    pub fn tick(&mut self, now: f64) {
        for j in self.jobs.iter_mut().filter(|j| j.running()) {
            j.seconds = j.started.map(|t| (now - t).max(0.0));
        }
    }

    /// A running job ended: done with its brief, or failed with the reason. A job asked to stop
    /// ends cancelled whatever it reached.
    pub fn finish(&mut self, id: u32, now: f64, outcome: Result<Brief, String>) -> Result<&Job, String> {
        let j = self.find(id)?;
        let State::Running { stopping, .. } = j.state else { return Err(format!("Job {id} is not running.")) };
        j.seconds = j.started.map(|t| (now - t).max(0.0));
        j.state = match outcome {
            _ if stopping => State::Cancelled,
            Ok(b) => {
                j.brief = Some(b);
                State::Done
            }
            Err(why) => State::Failed { why },
        };
        Ok(j)
    }

    /// Cancel a job: a queued one never runs; a running one is asked to stop.
    pub fn cancel(&mut self, id: u32) -> Result<Cancel, String> {
        let j = self.find(id)?;
        match &mut j.state {
            State::Queued => {
                j.state = State::Cancelled;
                j.snapshot = None;
                Ok(Cancel::Dropped)
            }
            State::Running { stopping, .. } => {
                *stopping = true;
                Ok(Cancel::Stop)
            }
            _ => Err(format!("“{}” has already finished.", j.name)),
        }
    }

    /// Take a job out of the list (not while it runs: cancel it first).
    pub fn remove(&mut self, id: u32) -> Result<(), String> {
        let k = self.jobs.iter().position(|j| j.id == id).ok_or(format!("There is no job {id} in the queue."))?;
        if self.jobs[k].running() {
            return Err(format!("“{}” is running: cancel it first.", self.jobs[k].name));
        }
        self.jobs.remove(k);
        Ok(())
    }

    /// Take out every finished job.
    pub fn clear_finished(&mut self) -> Vec<u32> {
        let gone: Vec<u32> = self.jobs.iter().filter(|j| j.finished()).map(|j| j.id).collect();
        self.jobs.retain(|j| !j.finished());
        gone
    }

    /// Move a queued job `by` places among the queued jobs (negative: sooner). Running and
    /// finished jobs keep their places.
    pub fn shift(&mut self, id: u32, by: i32) -> Result<(), String> {
        let k = self.jobs.iter().position(|j| j.id == id).ok_or(format!("There is no job {id} in the queue."))?;
        if self.jobs[k].state != State::Queued {
            return Err(format!("Only a job still waiting can be moved; “{}” is not.", self.jobs[k].name));
        }
        let slots: Vec<usize> = self.jobs.iter().enumerate().filter(|(_, j)| j.state == State::Queued).map(|(i, _)| i).collect();
        let at = slots.iter().position(|&i| i == k).unwrap_or(0) as i64;
        let to = (at + by as i64).clamp(0, slots.len() as i64 - 1) as usize;
        let mut q: Vec<Job> = slots.iter().map(|&i| self.jobs[i].clone()).collect();
        let j = q.remove(at as usize);
        q.insert(to, j);
        for (&i, j) in slots.iter().zip(q) {
            self.jobs[i] = j;
        }
        Ok(())
    }

    /// Run every queued job here, in turn, with `solve` (the command line's batch and the
    /// benchmarks; the window runs them on threads of their own). Returns the ids in the order
    /// they ran.
    pub fn run_all(&mut self, mut solve: impl FnMut(u32, &Snapshot) -> Result<Brief, String>, mut now: impl FnMut() -> f64) -> Vec<u32> {
        let mut ran = vec![];
        let keep = self.limit;
        self.limit = 1;
        while let Some((id, s)) = self.start_next(now()).pop() {
            let r = solve(id, &s);
            let _ = self.finish(id, now(), r);
            ran.push(id);
        }
        self.limit = keep;
        ran
    }
}

/// Solve a snapshot as the window's Solve does (its steps, or one linear static step).
pub fn solve(s: &Snapshot) -> Result<crate::Results, String> {
    crate::solve_for(&s.model, s.which)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Analysis;

    fn snap() -> Result<Snapshot, String> {
        Ok(Snapshot::of(&Model::new(Analysis::Frame), None))
    }

    #[test]
    fn jobs_start_in_order_up_to_the_limit() {
        let mut q = Queue::default();
        let a = q.add("a", Source::Design, snap());
        let b = q.add("b", Source::Design, snap());
        let c = q.add("", Source::Design, snap());
        assert_eq!(q.get(c).unwrap().name, "Job 3");
        assert_eq!(q.start_next(0.0).iter().map(|x| x.0).collect::<Vec<_>>(), vec![a]);
        assert!(q.start_next(0.0).is_empty(), "one at a time by default");
        q.set_limit(2).unwrap();
        assert_eq!(q.start_next(0.0).iter().map(|x| x.0).collect::<Vec<_>>(), vec![b]);
        assert_eq!(q.running(), 2);
        q.finish(a, 2.5, Ok(Brief::default())).unwrap();
        assert_eq!(q.get(a).unwrap().seconds, Some(2.5));
        assert_eq!(q.start_next(3.0).iter().map(|x| x.0).collect::<Vec<_>>(), vec![c]);
        assert!(q.set_limit(0).is_err() && q.set_limit(MOST_AT_ONCE + 1).is_err());
    }

    #[test]
    fn moving_reorders_only_the_waiting_jobs() {
        let mut q = Queue::default();
        let ids: Vec<u32> = (0..4).map(|k| q.add(&k.to_string(), Source::Design, snap())).collect();
        q.start_next(0.0); // the first runs
        assert!(q.shift(ids[0], 1).is_err(), "a running job keeps its place");
        q.shift(ids[3], -2).unwrap();
        assert_eq!(q.jobs.iter().map(|j| j.id).collect::<Vec<_>>(), vec![ids[0], ids[3], ids[1], ids[2]]);
        q.shift(ids[3], -5).unwrap(); // clamped: still the first waiting
        q.shift(ids[1], 9).unwrap();
        assert_eq!(q.jobs.iter().map(|j| j.id).collect::<Vec<_>>(), vec![ids[0], ids[3], ids[2], ids[1]]);
    }

    #[test]
    fn cancel_and_remove_follow_the_state() {
        let mut q = Queue::default();
        let (a, b) = (q.add("a", Source::Design, snap()), q.add("b", Source::Design, snap()));
        q.start_next(0.0);
        assert!(q.remove(a).is_err(), "not while it runs");
        assert_eq!(q.cancel(b), Ok(Cancel::Dropped));
        assert_eq!(q.get(b).unwrap().state, State::Cancelled);
        assert!(q.start_next(0.0).is_empty(), "a cancelled job never runs");
        assert_eq!(q.cancel(a), Ok(Cancel::Stop));
        q.finish(a, 1.0, Ok(Brief::default())).unwrap();
        assert_eq!(q.get(a).unwrap().state, State::Cancelled, "asked to stop: cancelled, whatever it reached");
        assert!(q.cancel(a).is_err() && q.finish(a, 1.0, Ok(Brief::default())).is_err());
        let f = q.add("bad", Source::File { path: "x.dmesh".into() }, Err("x.dmesh: no such file".into()));
        assert!(matches!(&q.get(f).unwrap().state, State::Failed { why } if why.contains("no such file")));
        assert_eq!(q.clear_finished(), vec![a, b, f]);
        assert!(q.jobs.is_empty());
    }

    #[test]
    fn a_snapshot_keeps_the_model_as_queued_and_a_variant_changes_only_its_copy() {
        let mut d = Doc::new(Model::new(Analysis::Frame));
        let s = Snapshot::of(&d.m, None);
        d.apply(Op::AddMember { from: [0.0, 0.0], to: [1.0, 0.0], kind: crate::model::MemberKind::Beam, section: None, material: None, z: [0.0, 0.0] }).unwrap();
        assert!(s.model.members.is_empty() && d.m.members.len() == 1);
        let before = d.m.clone();
        let v = Snapshot::variant(&d.m, None, vec![Op::AddMember { from: [1.0, 0.0], to: [2.0, 0.0], kind: crate::model::MemberKind::Beam, section: None, material: None, z: [0.0, 0.0] }]).unwrap();
        assert_eq!((v.model.members.len(), d.m == before), (2, true));
        assert!(Snapshot::variant(&d.m, None, vec![serde_json::from_value(serde_json::json!({ "Set": { "item": { "Node": { "id": 12345, "x": 0.0, "y": 0.0 } } } })).unwrap()]).is_err_and(|e| e.starts_with("Edit 1")));
        let j = serde_json::to_value(Queue::default().jobs).unwrap();
        assert!(j.as_array().unwrap().is_empty());
    }

    #[test]
    fn progress_comes_from_increments_and_time() {
        assert_eq!(progress_of(&Event::Converged { lambda: 0.25, iterations: 3 }), Some(0.25));
        assert_eq!(progress_of(&Event::Time { t: 1.0, of: 4.0, steps: 10 }), Some(0.25));
        assert_eq!(progress_of(&Event::Stage { text: "x".into() }), None);
        let mut q = Queue::default();
        let a = q.add("a", Source::Design, snap());
        q.start_next(10.0);
        q.progress(a, Some(0.5), 12.0);
        q.progress(a, None, 13.0);
        let j = serde_json::to_value(q.get(a).unwrap()).unwrap();
        assert_eq!((j["state"].as_str(), j["progress"].as_f64(), j["seconds"].as_f64()), (Some("running"), Some(0.5), Some(3.0)), "{j}");
    }
}
