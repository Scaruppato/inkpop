<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/inkpop-horizontal-white.svg">
    <img src="docs/inkpop-horizontal-black.svg" alt="InkPop" width="320">
  </picture>
</p>

<p align="center">
  Draw on your screen, hide what is private, copy a screenshot. One shortcut, then back to work.
</p>

<p align="center">
  <a href="https://github.com/Scaruppato/inkpop/releases/latest/download/InkPop.exe"><b>Download InkPop.exe</b></a>
  · <a href="https://scaruppato.github.io/inkpop/">Website and live demo</a>
  · Windows 10 and 11 · under 1 MB · no installer
</p>

<!-- Demo: record about 10 s with ScreenToGif, save it as docs/demo.gif, then replace this line with:
<p align="center"><img src="docs/demo.gif" alt="InkPop in use" width="800"></p> -->

## What it does
- **Draw on top of anything**: pen, highlighter, arrows, shapes, text and stickers, over any app or video.
- **Censor live**: pixelate or black out a part of the screen while the video or the page below keeps moving.
- **Click through**: keep drawings and censor boxes on top and still use the apps below them.
- **Screenshot to the clipboard**: press **S**, drag an area, paste it anywhere.
- **Stays out of the way**: lives in the tray, the bar folds into one small button and docks on any screen edge.
- **Light on the system**: one native exe written in Rust, no runtime, no account, no tracking.
- **12 languages**, picked from Windows automatically.

## Start
1. Download **InkPop.exe** and open it. Windows may show "Windows protected your PC" because the file is new and
   unsigned: click **More info** → **Run anyway**.
2. Press **Win+Shift+D** to draw. A short tour shows the rest the first time.
3. Press **Esc** to close the drawing layer. InkPop waits in the tray.

## Shortcuts
| Key | Action |
|---|---|
| **Win+Shift+D** | Open or close the drawing layer (change it in Settings) |
| **P** · **H** · **A** · **T** · **C** | Pen · Highlighter · Arrow · Text · Censor |
| **L** · **R** · **E** | Line · Rectangle · Ellipse |
| **I** | Pointer: use the apps below the drawing |
| **S** | Screenshot to the clipboard |
| **1–8** · mouse wheel | Color · Size |
| **Shift** | Perfect squares and circles, 45° lines |
| **Ctrl+Z** · **Ctrl+Y** · **Del** | Undo · Redo · Clear all |
| **Ctrl+C** · **Ctrl+S** | Copy the screen · Save a PNG |
| **F** · **W** · **V** · **Tab** | Static background · Whiteboard · Vertical bar · Hide the bar |

## Updates
InkPop checks this page for a new version at startup and once a day. When there is one, a notification offers it:
click to install, InkPop restarts on the new version. The download is checked against its SHA-256 before it
replaces the exe. Turn it off in Settings → *Check for updates automatically*.
The check is one request to the GitHub API and sends nothing about you.

## Build from source
Needs [Rust](https://rustup.rs) and the Visual Studio Build Tools (C++ workload, Windows SDK).

```
cargo build --release
```

The exe is `target/release/InkPop.exe`. `build.cmd` builds it, copies it next to the sources and starts it.

## Uninstall
Tray icon → untick *Start with Windows* → *Exit*, then delete InkPop.exe.
Settings are in the registry under `HKCU\Software\InkPop`.

## License
[MIT](LICENSE) © 2026 Scaruppato.
InkPop uses the Quicksand font (SIL Open Font License 1.1) and the windows-sys crates (MIT): see
[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
