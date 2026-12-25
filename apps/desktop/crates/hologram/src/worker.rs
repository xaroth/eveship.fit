use std::sync::{Arc, Condvar, Mutex};

use anyhow::Result;

use crate::{Eye, Frame, Model, Renderer};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub ship: i32,
    /// In pixels, of a side.
    pub size: u32,
    pub eye: Eye,
}

#[derive(Default)]
struct Requests {
    shot: Option<Shot>,
    closed: bool,
}

/// Draws on a thread of its own, so a slow GPU does not hold up the UI. Stops when dropped.
pub struct Worker {
    requests: Arc<(Mutex<Requests>, Condvar)>,
}

impl Worker {
    /// Calls `load` for every other ship, and `done` with each picture, both on its thread.
    pub fn spawn(
        load: impl Fn(i32) -> Result<Model> + Send + 'static,
        done: impl Fn(Shot, Result<Frame>) + Send + 'static,
    ) -> Self {
        let requests = Arc::new((Mutex::new(Requests::default()), Condvar::new()));
        let shared = requests.clone();
        std::thread::spawn(move || {
            let mut renderer = None;
            let mut loaded = None;
            while let Some(shot) = next(&shared) {
                let frame = (|| {
                    let renderer = match &mut renderer {
                        Some(renderer) => renderer,
                        none => none.insert(Renderer::new()?),
                    };
                    if loaded != Some(shot.ship) {
                        loaded = None;
                        renderer.load(&load(shot.ship)?)?;
                        loaded = Some(shot.ship);
                    }
                    renderer.draw(&shot.eye, shot.size)
                })();
                if frame.is_err() {
                    // The device can be lost; the next request starts afresh.
                    (renderer, loaded) = (None, None);
                }
                done(shot, frame);
            }
        });
        Self { requests }
    }

    /// Replaces a request that is still waiting.
    pub fn request(&self, shot: Shot) {
        self.requests.0.lock().expect("nothing panics while holding it").shot = Some(shot);
        self.requests.1.notify_one();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.requests.0.lock().expect("nothing panics while holding it").closed = true;
        self.requests.1.notify_one();
    }
}

fn next((requests, changed): &(Mutex<Requests>, Condvar)) -> Option<Shot> {
    let guard = requests.lock().expect("nothing panics while holding it");
    let mut guard = changed
        .wait_while(guard, |requests| requests.shot.is_none() && !requests.closed)
        .expect("nothing panics while holding it");
    if guard.closed { None } else { guard.shot.take() }
}
