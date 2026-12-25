//! Draws EVE's ships as the hologram the client shows while simulating a fit.
//!
//! A port of the WebGL viewer of [`@eveshipfit/hologram`](https://github.com/EVEShipFit/hologram) to `wgpu`. It
//! draws to memory, as GPUI has no way to show a texture on every platform.

mod camera;
mod mesh;
mod renderer;
mod worker;

pub use camera::{Camera, Eye};
pub use mesh::Mesh;
pub use renderer::{Frame, Model, Renderer};
pub use worker::{Shot, Worker};
