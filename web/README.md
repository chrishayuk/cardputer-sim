# Cardputer Sim — WASM frontend

First-pass browser build. Status: keyboard works, framebuffer blits at 60 fps, no audio yet, no scripting yet.

## Build the wasm bundle

Requires [`wasm-pack`](https://rustwasm.github.io/wasm-pack/installer/) and the wasm32 target installed once:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-pack   # or: brew install wasm-pack
```

Then from the repo root:

```bash
wasm-pack build crates/frontend-wasm --target web --out-dir ../../web/pkg
```

This produces `web/pkg/frontend_wasm.js` and `web/pkg/frontend_wasm_bg.wasm`, which `web/index.html` imports.

## Serve locally

Any static file server works. Two quick options:

```bash
# Python
python3 -m http.server -d web 8080

# Node
npx serve web
```

Then open <http://localhost:8080/> and click the screen to focus it.

## What works

- 240×135 framebuffer, scaled 3× via CSS with `image-rendering: pixelated`
- Keyboard input — printable keys + `Enter` / `Backspace` / `Tab` / `Escape` / arrows
- WebAudio output — `Enter` plays an 880 Hz beep (click **Enable audio** first, browsers require a user gesture)
- WS2812 LED rendered as a real glowing dot beside the screen
- Modifier indicators (FN / SHIFT / CTRL / OPT / ALT) and IMU readout in-frame
- Panel controls: **G0 tap**, headphone-jack toggle, IMU presets (flat / tilted)
- JS-side scripting API: `cardsim_set_imu`, `cardsim_set_jack`, `cardsim_btn_tap`, `cardsim_get_led`

## Deploy

A `.github/workflows/deploy-web.yml` is included. On push to `main` (or via the
**Run workflow** button) it builds the wasm bundle and publishes `web/` to
GitHub Pages. Enable Pages in your repo settings → "GitHub Actions" source,
and the site will live at `https://<user>.github.io/<repo>/` after the first
successful run.

## What's still TODO

- AudioWorklet instead of the deprecated ScriptProcessorNode
- WebSocket scripting bridge (so external tools can drive the browser sim
  the same way the native TCP scripting socket works)
- Drag-and-drop firmware loading (multiple firmwares in the bundle)
- Shared demo crate so `frontend-native` and `frontend-wasm` don't duplicate
  the tick logic
