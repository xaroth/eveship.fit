//! Gets EVE's data, and keeps it up to date while the app runs.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result};
use assets::{Assets, Progress};
use fitting::{Game, Texts};
use gpui::{App, AppContext as _, AsyncApp, Entity, SharedString, WeakEntity};

use crate::{session::Session, textures::Textures};

const CHECK_EVERY: Duration = Duration::from_secs(4 * 60 * 60);
const RETRY_AFTER: Duration = Duration::from_secs(10);
const SHOW_EVERY: Duration = Duration::from_millis(100);

/// One version of EVE's data, opened.
#[derive(Clone)]
pub struct Data {
    pub game: Arc<Game>,
    pub texts: Arc<Texts>,
    pub assets: Arc<Assets>,
    pub textures: Arc<Textures>,
}

impl Data {
    fn open(dir: &Path) -> Result<Option<Self>> {
        let Some(assets) = Assets::cached(dir)? else { return Ok(None) };
        let game = Game::new(assets.sde()?, assets.names()?).ok().context("the SDE is damaged")?;
        let texts = Texts::new(assets.texts()?).context("the texts are damaged")?;
        let assets = Arc::new(assets);
        Ok(Some(Self {
            game: Arc::new(game),
            texts: Arc::new(texts),
            textures: Arc::new(Textures::new(assets.clone())),
            assets,
        }))
    }
}

/// What is going on with the data.
#[derive(Default)]
pub enum Loading {
    #[default]
    Opening,
    Downloading(Arc<Progress>),
    /// Tries again by itself.
    Failed(SharedString),
    Done,
}

impl Loading {
    /// In words, and how far it is of 1 when that is known.
    pub fn describe(&self) -> (SharedString, Option<f32>) {
        match self {
            Self::Opening => ("Loading EVE's data".into(), None),
            Self::Downloading(progress) => {
                let (done, total) = progress.bytes();
                let megabytes = |bytes: u64| bytes / 1_000_000;
                match total {
                    0 => ("Looking for EVE's data".into(), None),
                    _ if done >= total => ("Unpacking EVE's data".into(), Some(1.0)),
                    _ => {
                        let text = format!("Downloading EVE's data: {} of {} MB", megabytes(done), megabytes(total));
                        (text.into(), Some(done as f32 / total as f32))
                    }
                }
            }
            Self::Failed(error) => (format!("Could not get EVE's data, trying again\n{error}").into(), None),
            Self::Done => ("".into(), None),
        }
    }
}

/// Opens what is there at once, and looks for something newer after.
pub fn follow(dir: PathBuf, session: &Entity<Session>, loading: &Entity<Loading>, cx: &mut App) {
    let (session, loading) = (session.downgrade(), loading.downgrade());
    cx.spawn(async move |cx| {
        // Only fails when the window is closed.
        let _ = run(dir, session, loading, cx).await;
    })
    .detach();
}

async fn run(
    dir: PathBuf,
    session: WeakEntity<Session>,
    loading: WeakEntity<Loading>,
    cx: &mut AsyncApp,
) -> Result<()> {
    let mut ready = open(&dir, &session, cx).await?.unwrap_or(false);
    loop {
        let updated = update(&dir, &loading, cx).await?;
        let opened = match updated {
            Ok(changed) if changed || !ready => open(&dir, &session, cx).await?,
            Ok(_) => Ok(true),
            Err(error) => Err(error),
        };
        ready |= matches!(opened, Ok(true));
        let next = match opened {
            Err(error) if !ready => Loading::Failed(format!("{error:#}").into()),
            Err(error) => {
                eprintln!("Cannot update EVE's data: {error:#}");
                Loading::Done
            }
            Ok(_) => Loading::Done,
        };
        loading.update(cx, |loading, cx| {
            *loading = next;
            cx.notify();
        })?;
        cx.background_executor().timer(if ready { CHECK_EVERY } else { RETRY_AFTER }).await;
    }
}

/// Whether there is something to open; the outer error is that the window is closed.
async fn open(dir: &Path, session: &WeakEntity<Session>, cx: &mut AsyncApp) -> Result<Result<bool>> {
    let dir = dir.to_owned();
    match cx.background_spawn(async move { Data::open(&dir) }).await {
        Ok(Some(data)) => {
            session.update(cx, |session, cx| session.set_data(data, cx))?;
            Ok(Ok(true))
        }
        Ok(None) => Ok(Ok(false)),
        Err(error) => Ok(Err(error)),
    }
}

async fn update(dir: &Path, loading: &WeakEntity<Loading>, cx: &mut AsyncApp) -> Result<Result<bool>> {
    let progress = Arc::new(Progress::default());
    loading.update(cx, |loading, cx| {
        *loading = Loading::Downloading(progress.clone());
        cx.notify();
    })?;
    let ticking = cx.spawn({
        let loading = loading.clone();
        async move |cx| {
            loop {
                cx.background_executor().timer(SHOW_EVERY).await;
                if loading.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        }
    });
    let dir = dir.to_owned();
    let updated = cx.background_spawn(async move { Assets::update(&dir, &progress) }).await;
    drop(ticking);
    Ok(updated)
}
