# Desktop app

A native desktop version of [eveship.fit](https://eveship.fit), in Rust with [GPUI](https://gpui.rs). No webview, no
JavaScript.

- v1 looks and works like the website.
- v2 adds other layouts, such as a pyfa-like one, on the same core.

Platforms: Windows, Linux and macOS.

Status: milestones 1 to 3 are built, and the parts of 4 and 5 that need no login. Tested on Linux under X11 with software rendering. The tests do not
cover a real GPU, Wayland, Windows and macOS.

## Running

```sh
cd apps/desktop
cargo run --release
cargo test --workspace   # needs a GPU, or lavapipe; downloads the data to target/eve-data
```

Linux needs the development files of fontconfig, Wayland, X11-xcb and xkbcommon-x11; `.github/workflows/desktop.yml` has
the package names. With `SCREENSHOTS=<folder>`, the tests save what they draw.

## What exists already

| Need                               | Source                                                          |
| ---------------------------------- | --------------------------------------------------------------- |
| Fit calculation and violations     | `esf-dogma-engine` 16 (crates.io)                               |
| Reading `sde.dat` and `names.dat`  | `esf-data` 16 (crates.io)                                       |
| EFT, DNA, esf/1, ESI, killmails    | `esf-format` 16 (crates.io)                                     |
| Icons and wheel textures           | `@eveshipfit/images` (npm)                                      |
| Hulls in 3D                        | `@eveshipfit/hologram` (npm); its viewer is ported to `wgpu`    |
| Windowing, layout, text, drag/drop | `gpui` 0.3 (crates.io, Apache-2.0)                              |
| Text fields, scrollbars            | `gpui-base` 1.1 (crates.io, Apache-2.0), builds with `gpui` 0.3 |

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
  online/     ESI killmails and market prices, zKillboard prices; no GPUI
  app/        GPUI
    data      opens the cached data, and follows updates
    session   the fit that is shown and its preview, the saved fits and the damage profiles
    tabs/     the open fits, each with its history, and the row of tabs
    layout    the layouts, and what they share
    placement moves and resizes the window, per platform
    clients   the services asked over the internet; tests replace them
    prices    what the open fit costs
    ui/       buttons, icons, tooltips, menus and dialogs
    ingame/   the layout of the website: item browser, wheel and statistics
```

`assets`, `fitting`, `hologram` and `online` do not know of each other; `app` connects them. Login gets a place when its
milestone needs it.

The open fits belong to the app and not to a layout. `Root` draws the row of tabs, and the layout below it. The `Session`
gives a layout the fit of the active tab. It emits `Switched` when that becomes another tab, on which a layout closes what
belongs to the fit before: cards, open bays, a name that is typed in. After an update of EVE's data or another damage
profile, a hidden tab is calculated again when it is shown. The last 25 closed tabs can be opened again.

Another layout is a folder next to `ingame/` and a case of `Layout`. It gets `Shared`: the session, how far the data is,
and the menus and dialogs. Nothing outside `ingame/` knows of its views, so the window can change its layout while a fit is
open. There is no setting for it while there is one layout.

The `ingame` layout is in three parts. The item browser and the statistics are at the left and right edge of the window
and as high as the room below the tabs; their lists scroll. The centre, with the wheel and all around it, is centred in the room between them.
Both can be closed. It is drawn in EVE's pixels at two scales, both in `ingame/arrange.rs`:

- The panels, the row of tabs, and tooltips, menus, dialogs and cards: `min(1, window width / (shown panels + centre))`. It is the rem size
  of the window.
- The centre: as large as fits the room left beside the panels and below the tabs, at most 3. It is drawn with a rem size of its own.

The smallest window is the centre and the row of tabs at 0.6.

Choices:

- **Game data**: downloaded from npm on first start, checked against npm's integrity hash and cached. About 85 MB
  unpacked, of which 49 MB are hulls. Checked for updates on start and every four hours, within the major versions the
  app can read. The app opens what it has, and swaps to the new version when it is there. Works offline afterwards.
- **Storage**: saved fits in `fits.json` and damage profiles in `damage-profiles.json`, in the platform's data folder. Later settings next to it, and refresh tokens in
  the OS keychain.
- **Login**: PKCE in the system browser, with a loopback callback.
- **Versions**: `gpui` is pinned exactly. GPUI is pre-1.0 and breaks its API between releases.

## Testing

- **Same numbers as the website**: `apps/desktop/replay` runs the fits and edits of `cases.ts` through
  `packages/fitting`, and writes the fit and its numbers after each step to `crates/fitting/tests/replay.jsonl`.
  `replay.rs` does the same on the desktop and compares. The file records the versions of the SDE and dogma engine, from
  `pnpm-lock.yaml`; the test downloads that SDE, and fails when `Cargo.lock` has another engine. After a change to
  `packages/fitting`, the cases or those versions, make the file again from the root of the repository:

  ```sh
  pnpm install
  pnpm exec vitest run --root apps/desktop/replay
  ```

- **Same look**: the hologram is compared with the screenshots in its package. The rest is compared by eye.
- **Interaction**: a test sends mouse and key events to a headless window.
- **Platforms**: CI tests on Linux, and builds on Windows and macOS.

## Milestones

Each one ends in an app that runs.

1. **Viewer** (built): paste a fit in any supported format, see the wheel, gauges and statistics, flown at all skills V.
2. **Editing** (built): item browser with search and filters, drag and drop, context menus, tooltips, hover previews,
   history.
3. **Whole fits** (built): saved fits, copy and share, drones, fighters, cargo, implants, boosters, structures, damage
   profiles.
4. **Online**: EVE login, skills, in-game fits; prices and killmail links (built).
5. **Parity and release**: mutations (built, except loading by item link), item info and ship bonuses (built),
   installers, signing, updates. The macOS bundle and Linux `.desktop` file still need an icon.

Go or no-go after milestone 1. It continues if, on real hardware:

- The wheel is visually equal to the website's, and the hull turns smoothly.
- A click shows its result within 16 ms.
- It runs on every platform v1 targets.

## Different from the website

Aside from what milestones 3 to 5 still add:

- The website saves to the browser or to a character; the app only to this computer, so its button says "Save".
- What needs a login is there, but off: the character, corporation and alliance fits, and the filter on skills.
- A mutated item is not loaded by its item link.
- Context menus cannot be opened with the keyboard, and the repair rate picker is walked with the arrows, not Tab.
- Tab past the end of an open card or popover goes to the start of the window.
- The editor of a mutated item and Show Info stay where they opened when the list under them scrolls.
- Fits are open in tabs. A hull or a saved fit opens in the current tab, and with Ctrl or the middle button in a new one.
  An import opens a new tab, unless the current one is empty. Tabs close without asking; a dot marks one with changes that
  are not saved. The keys are Ctrl+T, Ctrl+W or Ctrl+F4, Ctrl+Shift+T to open a closed one again, Ctrl+Tab, Ctrl+Shift+Tab,
  and Ctrl+1 to 8, with 9 for the last. On macOS it is Cmd, except for Ctrl+Tab. Tab does not reach the row.
- Tabs are not opened again after a restart. This is a later idea.
- The app has no page around the fitting window, so no character menu and no footer.
- The panels are attached to the window. Closing one makes the window narrower by its width and opening one wider, with
  the centre staying where it is on the screen. A maximized or fullscreen window stays, and the centre takes or gives the
  room. On Wayland the window only changes width.
- A button next to copy opens the fit on eveship.fit, in the browser.

## Risks

| Risk                                                   | Mitigation                                           |
| ------------------------------------------------------ | ---------------------------------------------------- |
| GPUI breaks its API                                    | Exact pins; only `app` uses GPUI                     |
| `gpui-base` lags behind `gpui`                         | Upgrade them together; only text fields need it      |
| Website and desktop drift apart, as rules exist twice  | Results generated from the TypeScript, checked in CI |
| CCP's developer license allows only non-commercial use | Free app; ship CCP's license notice                  |

## Open decisions

1. **EVE application.** Login needs a loopback callback URL registered at developers.eveonline.com, on a new application
   or the website's. Needed for milestone 4.
2. **Home.** Stay in this fork, or propose it to EVEShipFit. Matters before milestone 5, for naming and signing.
