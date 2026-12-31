# Kestrel

A lightweight screen recorder and streaming app for Windows, written in Rust. Capture, compositing,
encoding and the interface share one Direct3D 11 device, and there is no built-in web interface.

https://github.com/user-attachments/assets/bb4b256d-9f3f-4525-bbec-d4e428609999

![Kestrel in the Dusk theme](docs/pictures/studio-dusk.png)

## What it does

- **Sources:** games, windows, screens, webcams, web pages, images, text and colors, arranged in scenes
- **Recording:** H.264 or HEVC in MP4, up to 4K and 120 fps, with pause, chapter markers and file splitting
- **Replay buffer:** keeps what just happened, ready to save with a hotkey. It starts over when it is full
  and after each saved clip, or keeps the latest moments if you prefer
- **Streaming:** Twitch, YouTube, Kick, Facebook, Restream and custom servers, and it can record at the same time
- **Studio mode:** prepare a scene before viewers see it, with transitions
- **Sound:** mixer, noise suppression, push to talk and separate tracks
- **Global hotkeys, searchable settings, English and Spanish**
- **44 themes,** each with its own icons and panels, all drawn in code
- **Make it yours:** 17 icon styles, accent color, corners, backdrop, typeface, interface size, a theme for
  day and one for night, and a layout you can rearrange

| Xbox 360 | Windows 7 |
|---|---|
| ![Xbox 360 theme](docs/pictures/studio-xbox-360.png) | ![Windows 7 theme](docs/pictures/studio-windows-7.png) |

![The themes page](docs/pictures/themes.png)

## Build it

You need 64-bit Windows, [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```powershell
cargo build --release
```

The program is then at `target\release\kestrel.exe`.

To have your own build look for updates, set `KESTREL_UPDATES` to `owner/repository` while building.
Without it, Kestrel never checks for updates.

## Good to know

- Settings are kept in `%APPDATA%\Kestrel`. Set `KESTREL_DATA` to use another folder. The stream key is
  stored encrypted.
- Some older games show up black in exclusive fullscreen. Borderless mode helps.
- Web page sources need the Microsoft Edge WebView2 runtime, which Windows 11 includes.

## Tests

```powershell
cargo test --lib
```

The interface tests need a graphics device. Set `KESTREL_SHOTS` to an existing folder to save a picture
of every page in every theme.

## License

[MIT](LICENSE). See [THIRD-PARTY.md](THIRD-PARTY.md) for borrowed code. Kestrel is not connected to
Microsoft. Windows and Xbox are trademarks of Microsoft, and all artwork here was drawn from scratch.
