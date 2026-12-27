//! Coalescing refresh requests for the cache-filling singleton jobs (WarmMods, WarmVanilla,
//! Simulation). A request is never lost: it either marks a running job dirty (the job loops),
//! starts a job, or, if the runner joined a job that is already finishing, retries once that
//! job has left the table.
use crate::error::QmResult;
use crate::jobs::{JobCtx, JobId, JobKind, JobRunner};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

/// One compute pass; the refresher calls it again while requests keep arriving.
pub(crate) type RefreshBody = Arc<dyn Fn(&JobCtx) -> QmResult<Option<String>> + Send + Sync>;

const RETRY_WAIT: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Slot {
    dirty: bool,
    running: bool,
    last_id: Option<JobId>,
}

struct Inner {
    jobs: JobRunner,
    slots: Mutex<HashMap<JobKind, Slot>>,
}

#[derive(Clone)]
pub(crate) struct Refresher {
    inner: Arc<Inner>,
}

impl Refresher {
    pub(crate) fn new(jobs: JobRunner) -> Self {
        Self {
            inner: Arc::new(Inner {
                jobs,
                slots: Mutex::new(HashMap::new()),
            }),
        }
    }

    fn slots(&self) -> MutexGuard<'_, HashMap<JobKind, Slot>> {
        self.inner.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Ask for one more pass of `body` for `kind`; returns the job that will do it.
    pub(crate) fn request(&self, kind: JobKind, body: RefreshBody) -> JobId {
        self.request_with(kind, body, false)
    }

    /// Like `request`, but joins a running pass without asking for another one. Cache misses
    /// use this so repeated reads while loading do not queue extra passes.
    pub(crate) fn request_if_idle(&self, kind: JobKind, body: RefreshBody) -> JobId {
        self.request_with(kind, body, true)
    }

    fn request_with(&self, kind: JobKind, body: RefreshBody, if_idle: bool) -> JobId {
        let mut slots = self.slots();
        let slot = slots.entry(kind).or_default();
        if if_idle && slot.running {
            if let Some(id) = slot.last_id {
                return id;
            }
        }
        slot.dirty = true;
        if slot.running {
            if let Some(id) = slot.last_id {
                return id;
            }
        }
        slot.running = true;
        // The closure owns `token`; if the runner joins an existing job it drops the closure
        // before `spawn` returns. The job body cannot finish meanwhile: it needs `slots`.
        let token = Arc::new(());
        let held = token.clone();
        let me = self.clone();
        let run_body = body.clone();
        let id = self.inner.jobs.spawn(kind, move |ctx| {
            let _held = held;
            me.run(kind, &run_body, ctx)
        });
        slot.last_id = Some(id);
        if Arc::strong_count(&token) == 1 {
            // Joined a job we do not drive (finishing, or started elsewhere): retry after it.
            slot.running = false;
            drop(slots);
            self.retry_after(id, kind, body);
        }
        id
    }

    fn run(&self, kind: JobKind, body: &RefreshBody, ctx: &JobCtx) -> QmResult<Option<String>> {
        let mut last = Ok(None);
        loop {
            {
                let mut slots = self.slots();
                let slot = slots.entry(kind).or_default();
                if !slot.dirty {
                    slot.running = false;
                    break;
                }
                slot.dirty = false;
            }
            let guard = ResetOnPanic { r: self, kind };
            last = body(ctx);
            std::mem::forget(guard);
        }
        last
    }

    fn mark_stopped(&self, kind: JobKind) {
        self.slots().entry(kind).or_default().running = false;
    }

    fn retry_after(&self, id: JobId, kind: JobKind, body: RefreshBody) {
        let me = self.clone();
        let started = std::thread::Builder::new()
            .name("qm-refresh-retry".into())
            .spawn(move || {
                if !me.inner.jobs.wait_for(id, RETRY_WAIT) {
                    log::warn!("job {} still running; retrying {kind:?} anyway", id.0);
                }
                me.request(kind, body);
            });
        if let Err(e) = started {
            log::error!("could not start refresh retry thread: {e}");
        }
    }
}

/// A panicking body must not leave the slot marked running, or later requests would be ignored.
struct ResetOnPanic<'a> {
    r: &'a Refresher,
    kind: JobKind,
}

impl Drop for ResetOnPanic<'_> {
    fn drop(&mut self) {
        self.r.mark_stopped(self.kind);
    }
}
