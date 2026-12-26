use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context as _, Result};
use assets::Assets;
use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{Context, Corners, Entity, Pixels, Point, RenderImage, Window, canvas, prelude::*, px};
use hologram::{Camera, Frame, Mesh, Model, Shot, Worker};
use image::RgbaImage;

use crate::{session::Session, textures::render_image};

/// The files of the version of the data that is in use, for the thread that draws.
type Shelf = Arc<Mutex<Option<Arc<Assets>>>>;

/// The hull in the middle of the wheel: in 3D, or a picture of it where that does not work.
pub struct Hull {
    session: Entity<Session>,
    shelf: Shelf,
    worker: Worker,
    ship: Option<i32>,
    /// The ship at rest, also shown until the first frame is there.
    picture: Option<Arc<RenderImage>>,
    frame: Option<Arc<RenderImage>>,
    camera: Camera,
    /// When the camera last moved, while it does.
    moved: Option<Instant>,
    /// The shot last asked for.
    requested: Option<Shot>,
    rotates: bool,
    /// In logical pixels, and pixels of the screen.
    side: f32,
    pixels: u32,
}

impl Hull {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        cx.observe(&session, |this, _, cx| this.follow(cx)).detach();
        let (sender, mut frames) = mpsc::unbounded();
        let shelf = Shelf::default();
        let files = shelf.clone();
        let worker = Worker::spawn(
            move |ship| {
                let assets = files.lock().expect("nothing panics while holding it").clone();
                load(assets.as_deref().context("there is no data")?, ship)
            },
            move |shot, frame| {
                // Only fails when the window is closed.
                let _ = sender.unbounded_send((shot, frame));
            },
        );
        cx.spawn(async move |this, cx| {
            while let Some((shot, frame)) = frames.next().await {
                if this.update(cx, |this, cx| this.receive(shot, frame, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            session,
            shelf,
            worker,
            ship: None,
            picture: None,
            frame: None,
            camera: Camera::default(),
            moved: None,
            requested: None,
            rotates: true,
            side: 1.0,
            pixels: 1,
        }
    }

    /// Shows the ship of the fit that is open.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let ship = session.simulation().map(|simulation| simulation.fit().ship.type_id);
        let assets = session.data().map(|data| data.assets.clone());
        *self.shelf.lock().expect("nothing panics while holding it") = assets.clone();
        if ship == self.ship {
            return;
        }
        self.ship = ship;
        self.camera = Camera::default();
        self.requested = None;
        for image in [self.picture.take(), self.frame.take()].into_iter().flatten() {
            cx.drop_image(image, None);
        }
        cx.notify();

        let path = ship.zip(assets).and_then(|(ship, assets)| assets.hologram.ship(ship)?.screenshot);
        let Some(path) = path else { return };
        let decoding = cx.background_spawn(async move { open(&path) });
        cx.spawn(async move |this, cx| {
            let Ok(mut picture) = decoding.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.ship == ship {
                    picture.pixels_mut().for_each(|pixel| pixel.0.swap(0, 2));
                    let (width, height) = picture.dimensions();
                    this.picture = Some(render_image(width, height, picture.into_raw()));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn receive(&mut self, shot: Shot, frame: Result<Frame>, cx: &mut Context<Self>) {
        // A frame on its way while the picture took over is of the old pose.
        if Some(shot.ship) != self.ship || (!self.rotates && frame.is_ok()) {
            return;
        }
        match frame {
            Ok(frame) => {
                let frame = render_image(frame.size, frame.size, frame.bgra);
                if let Some(before) = self.frame.replace(frame) {
                    cx.drop_image(before, None);
                }
            }
            Err(error) => {
                eprintln!("Cannot show the hull in 3D: {error:#}");
                self.rotates = false;
            }
        }
        cx.notify();
    }

    pub fn resize(&mut self, side: f32, pixels: u32, cx: &mut Context<Self>) {
        (self.side, self.pixels) = (side, pixels);
        cx.notify();
    }

    /// Whether the ship can be shown in 3D.
    pub fn has_model(&self) -> bool {
        let assets = self.shelf.lock().expect("nothing panics while holding it");
        self.ship.zip(assets.as_ref()).is_some_and(|(ship, assets)| assets.hologram.ship(ship).is_some())
    }

    pub fn rotates(&self) -> bool {
        self.rotates
    }

    pub fn set_rotates(&mut self, rotates: bool, cx: &mut Context<Self>) {
        self.rotates = rotates;
        // From rest, which the picture is of, so that 3D starts as the website's does.
        self.camera = Camera::default();
        self.moved = None;
        self.requested = None;
        if let Some(frame) = self.frame.take() {
            cx.drop_image(frame, None);
        }
        cx.notify();
    }

    pub fn rotate(&mut self, moved: Point<Pixels>, cx: &mut Context<Self>) {
        if self.rotates {
            let turn = 4.0 / self.side;
            self.camera.rotate(-f32::from(moved.x) * turn, f32::from(moved.y) * turn);
            cx.notify();
        }
    }

    pub fn zoom(&mut self, scrolled: Pixels, cx: &mut Context<Self>) {
        if self.rotates {
            // Up, which is positive here, goes nearer.
            self.camera.zoom((-f32::from(scrolled) * 0.0015).exp());
            cx.notify();
        }
    }

    #[cfg(test)]
    pub fn is_ready(&self) -> bool {
        if !self.has_model() {
            return true;
        }
        if self.rotates { self.frame.is_some() && self.moved.is_none() } else { self.picture.is_some() }
    }

    fn request_frame(&mut self, window: &Window) {
        let Some(ship) = self.ship.filter(|_| self.has_model()) else { return };
        let now = Instant::now();
        let elapsed = self.moved.map(|before| now - before).unwrap_or_default();
        let moving = self.camera.advance(elapsed);
        self.moved = moving.then_some(now);
        let shot = Shot { ship, size: self.pixels, eye: self.camera.eye() };
        if self.requested != Some(shot) {
            self.requested = Some(shot);
            self.worker.request(shot);
        }
        if moving {
            window.request_animation_frame();
        }
    }
}

impl Render for Hull {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.rotates {
            self.request_frame(window);
        }
        let image = self.frame.clone().filter(|_| self.rotates).or_else(|| self.picture.clone());
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                if let Some(image) = image {
                    let circle = Corners::all(bounds.size.width / 2.0);
                    let _ = window.paint_image(bounds, bounds, circle, image, 0, false);
                }
            },
        )
        .size(px(self.side))
    }
}

fn load(assets: &Assets, ship: i32) -> Result<Model> {
    let files = assets.hologram.ship(ship).context("the ship has no mesh")?;
    let open_all = |paths: &[std::path::PathBuf]| paths.iter().map(|path| open(path)).collect::<Result<_>>();
    Ok(Model {
        mesh: Mesh::read(&std::fs::read(&files.mesh)?)?,
        normal_maps: open_all(&files.normal_maps)?,
        nebula: open_all(&files.nebula)?,
        grid: open(&files.grid)?,
    })
}

fn open(path: &Path) -> Result<RgbaImage> {
    Ok(image::open(path).with_context(|| path.display().to_string())?.to_rgba8())
}
