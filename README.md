![Rusty Spec](docs/images/banner.svg)

# Spec

Inspect a Windows screenshot at pixel level. [Download the latest Windows release](https://github.com/rusty-win-tools/Spec/releases/latest).

## Bring in one image

- **Open image** (`Ctrl+O`) or drop one PNG, JPEG, BMP or WebP file. **Paste image** reads a bitmap from the clipboard only when clicked. For a region, select it with Windows Snipping Tool (`Win+Shift+S`), then paste it here.
- **Capture…** (`Ctrl+Shift+S`) asks before each capture. Move Spec to the intended monitor, close sensitive content, then choose **Capture now**. Spec hides briefly and captures that whole monitor once. Canceling doesn't capture anything.
- Imports assume **96 DPI**. Set the source DPI next to the dimensions to match the monitor the screenshot came from: 120 at 125%, 144 at 150%, 192 at 200%. Direct captures use the Windows DPI reported for Spec's window. A single scale applies to the entire image.

## Inspect

Wheel over a point to zoom in or out. Right- or middle-drag to pan, or enable **Pan** to use the left button. **Fit** (`F`) recenters, **1:1** (`1`) maps one image pixel to one display pixel, and `+` / `−` zoom about the center. The optional pixel grid appears at high zoom. Image pixels are sampled directly, not from the zoomed display.

Click twice or left-drag from **A** to **B**. **Next pin** lets you replace either endpoint. Arrow keys nudge the last pin one pixel. `Esc` clears the pins. The tools share the same image and pins.

- **Color & contrast** — pick text at A and background at B. Click a hex or RGB button to copy a color, or use `Ctrl+C` for the pixel under the pointer (otherwise the last pin). The preview and report use WCAG 2.2 sRGB relative luminance. Normal text needs 4.5:1 for AA or 7:1 for AAA; large text needs 3:1 or 4.5:1 respectively. Large means at least 18 pt regular or 14 pt bold. Relevant UI components and graphics need 3:1 for AA. Pass/fail uses the unrounded ratio. Sample solid pixels away from antialiasing; this is not a full accessibility audit.
- **Measure** — coordinates start at `(0, 0)` in the top-left. Deltas are signed B minus A; length is center-to-center. Gap X/Y counts pixels strictly between the two endpoint columns/rows. For a gutter, place A inside it: **Solid span** measures contiguous width and height, stopping where any color channel differs from A by more than the tolerance. DIPs = physical pixels × 96 / source DPI.
- **Edge check** — put A on the first pixel after a boundary and drag along the expected edge to B. Auto follows the longer axis. Each line searches within **Radius** of A for the nearest adjacent-pixel jump at least **Min jump** in any RGB channel. The most frequent boundary is the blue reference; aligned runs are green, deviations amber, and missing lines are counted separately. Select a shifted run to zoom there. Reduce radius around nearby competing edges, or lower the jump for subtle edges. Noise, gradients and decorations can produce false matches. Reports include all runs.

`Ctrl+B` toggles the sidebar. Theme and sidebar preferences are saved under `%LOCALAPPDATA%\Spec`.

## Scope and privacy

Spec does not upload, log or auto-save images, poll the clipboard, register global shortcuts or run a background capture service. Opening a new image replaces the workspace; **Clear** releases the current image and pins. Copies go to the Windows clipboard, which may have history or sync enabled. Windows file dialogs may remember paths.

Images use 8-bit sRGB assumptions; transparency is composited over white. No ICC/HDR correction or animated playback. GDI capture may omit the pointer, protected content and hardware overlays. Prefer a lossless PNG for precise color work. Limits: 128 MiB per file, 16,384 pixels per side and 33,554,432 pixels total, subject to decoder/memory limits.

## Build and test

Use Windows x64 or ARM64, current stable Rust (MSVC), Visual Studio C++ build tools, Windows SDK and PowerShell. The vendored `pulse_ui` uses eframe/egui with OpenGL. The app uses `image`, `arboard`, `rfd`, `anyhow` and `windows-sys` (GDI/DWM). No external capture program, service or API key is required.

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
.\release.ps1
```

Tests use synthetic pixels and in-memory images; they never read your screen or clipboard. The release script verifies the build and creates the Windows distribution in `dist`.
