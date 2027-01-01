<p align="center"><img src="docs/images/banner.svg" width="100%" alt="Rusty Spec: Measure spacing, colors and contrast on screen"></p>
<h1 align="center"><img src="docs/images/icon.svg" width="40" height="40" align="middle" alt=""> Rusty Spec</h1>
<p align="center">
  <a href="https://github.com/rusty-win-tools/Spec/actions/workflows/windows.yml"><img src="https://github.com/rusty-win-tools/Spec/actions/workflows/windows.yml/badge.svg?branch=main" alt="Windows CI and release"></a>
  <a href="https://github.com/rusty-win-tools/Spec/actions/workflows/security.yml"><img src="https://github.com/rusty-win-tools/Spec/actions/workflows/security.yml/badge.svg?branch=main" alt="Repository security"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>
<p align="center"><a href="#windows-downloads">Install</a> &middot; <a href="#bring-in-one-image">Bring in one image</a> &middot; <a href="#scope-and-privacy">Privacy</a> &middot; <a href="#build-and-test">Build</a> &middot; <a href="https://github.com/rusty-win-tools/Spec/blob/main/docs/images/icon.ico?raw=true">Windows icon</a></p>

Inspect a Windows screenshot at pixel level. Import a file or capture one display, zoom in and place two pins to compare points on the original image.

## Windows downloads

Choose the download that matches **Settings > System > About > System type**. No GitHub account is required.

| Your PC | Installer | Portable |
| --- | --- | --- |
| Intel or AMD (x64) | [Install x64](https://github.com/rusty-win-tools/Spec/releases/latest/download/Spec-windows-x64.msi) | [x64 ZIP](https://github.com/rusty-win-tools/Spec/releases/latest/download/Spec-windows-x64.zip) |
| Windows on Arm (ARM64) | [Install ARM64](https://github.com/rusty-win-tools/Spec/releases/latest/download/Spec-windows-arm64.msi) | [ARM64 ZIP](https://github.com/rusty-win-tools/Spec/releases/latest/download/Spec-windows-arm64.zip) |

- **Installer:** Close the app before updating. Run the MSI, then open **Rusty Spec** from Start. It installs for your account only. Uninstall in **Settings > Apps** without removing your data or portable copies.
- **Portable:** Extract the **entire ZIP** into a new folder and run `Spec.exe`. Keep `rusty-spec-engine.exe`, the runtime, resources and subfolders together.

Both formats contain the WinUI 3 app, its local Rust engine, .NET and the Windows App SDK.
`Spec.exe` alone is not a portable copy. To check the download in PowerShell, run
`Get-FileHash .\Spec-windows-x64.msi -Algorithm SHA256`, replacing the filename with your MSI or ZIP.
Compare the hash with the entry in [SHA256SUMS.txt](https://github.com/rusty-win-tools/Spec/releases/latest/download/SHA256SUMS.txt) from the same release.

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

`Ctrl+B` toggles the sidebar. Theme and sidebar preferences are saved under `%LOCALAPPDATA%\Rusty\Spec.WinUI`.

## Scope and privacy

Spec does not upload, log or auto-save images, poll the clipboard, register global shortcuts or run a background capture service. Opening a new image replaces the workspace; **Clear** releases the current image and pins. Copies go to the Windows clipboard, which may have history or sync enabled. Windows file dialogs may remember paths.

Images use 8-bit sRGB assumptions; transparency is composited over white. No ICC/HDR correction or animated playback. GDI capture may omit the pointer, protected content and hardware overlays. Prefer a lossless PNG for precise color work. Limits: 128 MiB per file, 16,384 pixels per side and 33,554,432 pixels total, subject to decoder/memory limits.

## App updates

**App updates > Check for updates** compares this copy with the latest stable release on GitHub.
Turn on **Check automatically** for daily checks while the app is open and an in-app notice for each new version.
Checks are optional and off by default. They request only this app's public release address, never upload
your files or install anything. Check preferences and results are saved locally.

## Worksets and offline guide

Open **Worksets** from the sidebar or press **Ctrl+Alt+J**. Search page names,
saved worksets and the built-in guide. Press Enter to open the first matching page.
Choose **Build**, add pages in the order you use them, rearrange the steps and
save a named workset. Reopen it under **Saved** and choose a step to go there.
Press **Ctrl+Alt+J** again to pick up at the next step. A step changes the view;
it never automatically runs a command. Up to 24 worksets are stored locally in
`worksets.txt` alongside appearance settings.

To reuse inputs, drop them into the app first. **Attach last drop** adds up to
64 local paths to a draft. Saving records the paths in plain text, not the files
or unsaved changes. Review the list and use **Open inputs in this view** to send
it through the normal drop handler. Existing format and item limits still apply.
Removing a workset never removes source files.

From Hub or a shortcut, `Spec.exe --handoff "C:\Example\input"` routes local
paths through the same import flow at startup. Use supported input types only.

## WinUI 3 and local builds

The Windows downloads use WinUI 3 and a local Rust engine. Settings and
Worksets live in `%LOCALAPPDATA%\Rusty\Spec.WinUI`, separate from the classic app.

For a framework-dependent build, use the .NET 10 SDK, Windows App Runtime 2, stable Rust
for MSVC, Visual C++ tools and the Windows SDK:

```powershell
dotnet build .\winui\RustySpec.csproj -c Release -r win-x64 -p:Platform=x64
cargo test --locked --release --manifest-path .\winui\engine\Cargo.toml
```

Open `Spec.exe` in the build output. Keep `rusty-spec-engine.exe` and
the other output files beside it. Press **Ctrl+Alt+J** for Worksets and help.

For a self-contained build, run `.\release.ps1` from the repository root.
It checks the Rust engine, publishes the WinUI project and verifies the ZIP
under `dist`. The root Cargo project also contains the classic interface.
GitHub Actions builds x64 and ARM64, checks the installers against the ZIPs,
and publishes both formats and checksums only for the PR merge at the tip of `main`.

## Build and test

Use Windows x64 or ARM64, current stable Rust (MSVC), Visual Studio C++ build tools, Windows SDK and PowerShell. The vendored `pulse_ui` uses eframe/egui with OpenGL. The app uses `image`, `arboard`, `rfd`, `anyhow` and `windows-sys` (GDI/DWM). No external capture program, service or API key is required.

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
.\release.ps1
```

Tests use synthetic pixels and in-memory images; they never read your screen or clipboard. The release script verifies the build and creates the Windows distribution in `dist`.

### Build the Windows installer

From the repository root in PowerShell 7.3 or later, with the .NET 10 SDK:

```powershell
.\release.ps1 -Architecture x64
.\installer\build.ps1 -Architecture x64
```

Use `arm64` in both commands for Windows on Arm. The installer script restores WiX 5.0.2
in a temporary folder and checks every installed file against the ZIP before writing
the MSI to `dist`.
