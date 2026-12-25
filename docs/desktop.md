# Desktop app

A native desktop version of [eveship.fit](https://eveship.fit), in Rust with [GPUI](https://gpui.rs). No webview, no
JavaScript.

- v1 looks and works like the website.
- v2 adds other designs, such as a pyfa-like one, on the same core.

Platforms: Windows, Linux and macOS.

Status: milestone 1, the viewer, is built. It runs on Linux under X11 with software rendering. Not yet tried: a real GPU,
Wayland, Windows and macOS.

## Running

```sh
cd apps/desktop
cargo run --release
cargo test --workspace   # needs a GPU, or lavapipe; downloads the data to target/eve-data
```

Linux needs the development files of fontconfig, Wayland, X11-xcb and xkbcommon-x11; `.github/workflows/desktop.yml` has
the package names. With `SCREENSHOTS=<folder>`, the tests save what they draw.

## What exists already

| Need                               | Source                                                               |
| ---------------------------------- | -------------------------------------------------------------------- |
| Fit calculation and violations     | `esf-dogma-engine` 16 (crates.io)                                    |
| Reading `sde.dat` and `names.dat`  | `esf-data` 16 (crates.io)                                            |
| EFT, DNA, esf/1, ESI, killmails    | `esf-format` 16 (crates.io)                                          |
| Icons and wheel textures           | `@eveshipfit/images` (npm)                                           |
| Hulls in 3D                        | `@eveshipfit/hologram` (npm); its viewer is ported to `wgpu`         |
| Windowing, layout, text, drag/drop | `gpui` 0.3 (crates.io, Apache-2.0)                                   |
| Inputs, popovers, menus, lists     | `gpui-component` 1.1 (crates.io, Apache-2.0), builds with `gpui` 0.3 |

## What needs porting

Only TypeScript. Line counts are without tests, stories and generated code.

| From                   | Lines       | What                                                             | Size |
| ---------------------- | ----------- | ---------------------------------------------------------------- | ---- |
| `packages/fitting`     | 2.0k        | Edits, undo, previews, placement rules, usage, mutations, prices | M    |
| `packages/sde-loader`  | 1.2k        | Market trees, variations, attribute texts                        | S    |
| `packages/react-hooks` | 2.4k        | Characters, saved fits, damage profiles, number formats          | M    |
| `packages/esi`         | 0.4k        | ESI client and login                                             | M    |
| `packages/zkillboard`  | 38          | Prices                                                           | S    |
| `packages/ui-ingame`   | 9.0k + 4.2k | Every component, and its CSS                                     | L    |
| `apps/web`             | 1.3k + 1.0k | Page shell. Migration, OG image and worker are web only          | S    |

The UI is most of the work. The largest parts are the wheel, the item browser and the mutation editor.

## Drawing the wheel

The website relies on CSS that GPUI 0.3 has no equivalent for. GPUI only rotates and tints single-colour sprites.

| Website                                       | Desktop                                           |
| --------------------------------------------- | ------------------------------------------------- |
| Rotated, masked and tinted slot textures      | Composited on the CPU into a cached `RenderImage` |
| `plus-lighter` edges and additive icon layers | Same                                              |
| `conic-gradient` masks of the gauges          | Same                                              |
| `clip-path` hit areas                         | Hit test on angle and radius                      |
| Text along an arc (`textPath`)                | Rendered by `resvg` into an image; not yet tried  |
| Implant and booster tracks, fighter arcs      | `PathBuilder::arc_to`                             |

Every part of the wheel is a `Piece`: the rings, a slot, a gauge. A piece is drawn off the UI thread, once for each
size and look, and again only when that changes. What is shown stays until the new pieces are ready. Replaced images are
released with `drop_image`; GPUI keeps them on the GPU otherwise.

Measured at 1592 px, with 12 CPU threads and without a GPU:

| Step                            | Time   |
| ------------------------------- | ------ |
| Recalculate after a click       | 1.4 ms |
| Draw the slot that was clicked  | 1.5 ms |
| Draw the whole wheel            | 164 ms |
| Draw a frame of the hull, in 3D | 33 ms  |

The website adds the light of the edges to what is behind them. GPUI has no such blending, so the app draws white over
it, which is slightly darker where the hull is bright.

## Drawing the hull

GPUI cannot show a texture of another renderer on every platform. The `hologram` crate draws with its own `wgpu` device
on a thread of its own, reads the picture back, and the app shows it as an image. The shaders and camera are ported from
the WebGL viewer. On the four ships tested, the result is off by 1 to 4 of 255 on average from the screenshots in the
package.

Without a working GPU driver, or in 2D, the app shows the screenshot from the package.

## Structure

A Cargo workspace in `apps/desktop`, separate from the pnpm one.

```text
apps/desktop/crates/
  assets/     downloads and caches the npm packages, and finds files in them
  fitting/    reads and calculates fits, formats numbers; no UI, no I/O
  hologram/   draws a hull in 3D into memory; no GPUI
  app/        GPUI
    session   the open fit, which every view observes
    ingame/   the v1 design: wheel and statistics
```

`assets`, `fitting` and `hologram` do not know of each other; `app` connects them. A v2 design is another folder next to
`ingame/` on the same `Session`. Storage, ESI and login get a place when their milestone needs them.

Choices:

- **Game data**: downloaded from npm on first start, checked against npm's integrity hash and cached. About 85 MB
  unpacked, of which 49 MB are hulls. Checked for updates once a day, within the major versions the app can read. Works
  offline afterwards.
- **Storage**: saved fits as esf/1 files, settings as JSON, in the platform's data folder. Refresh tokens in the OS
  keychain.
- **Login**: PKCE in the system browser, with a loopback callback.
- **Versions**: `gpui` is pinned exactly. GPUI is pre-1.0 and breaks its API between releases.

## Testing

- **Same numbers as the website**: one Rifter is compared with what the website shows. From milestone 2, a script runs
  fits and edits through `packages/fitting` and writes the results as JSON, which the Rust tests replay.
- **Same look**: the hologram is compared with the screenshots in its package. The wheel is compared by eye.
- **Interaction**: a test sends mouse and key events to a headless window.
- **Platforms**: CI tests on Linux, and builds on Windows and macOS.

## Milestones

Each one ends in an app that runs.

1. **Viewer** (built): paste a fit in any supported format, see the wheel, gauges and statistics, flown at all skills V.
   Click a slot to change its state, drag and scroll to look around the hull. Killmail links, service slots, fighters
   and fuel are not there yet.
2. **Editing**: item browser with search and filters, drag and drop, context menus, tooltips, hover previews, undo.
3. **Whole fits**: saved fits, copy and share, drones, fighters, cargo, implants, boosters, structures, damage profiles.
4. **Online**: EVE login, skills, in-game fits, prices, killmail links.
5. **Parity and release**: mutations, item info, ship bonuses, installers, signing, updates.

Go or no-go after milestone 1. It continues if, on real hardware:

- The wheel is visually equal to the website's, and the hull turns smoothly.
- A click shows its result within 16 ms.
- It runs on every platform v1 targets.

## Risks

| Risk                                                   | Mitigation                                           |
| ------------------------------------------------------ | ---------------------------------------------------- |
| GPUI breaks its API                                    | Exact pins; only `app` uses GPUI                     |
| `gpui-component` lags behind `gpui`                    | Upgrade them together; own widgets for the EVE look  |
| Website and desktop drift apart, as rules exist twice  | Results generated from the TypeScript, checked in CI |
| CCP's developer license allows only non-commercial use | Free app; ship CCP's license notice                  |

## Open decisions

1. **EVE application.** Login needs a loopback callback URL registered at developers.eveonline.com, on a new application
   or the website's. Needed for milestone 4.
2. **Home.** Stay in this fork, or propose it to EVEShipFit. Matters before milestone 5, for naming and signing.
