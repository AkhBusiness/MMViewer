<img src="icon.svg" alt="MMViewer icon" width="96" height="96">

# MMViewer

Plays video and audio on Windows. Free, without ads.

MMViewer is new. Version 0.0.1 opens one video and plays it, with play, pause, seek, volume and full screen. What comes next is in the [roadmap](ROADMAP.md).

## Installing

Windows may show **"Windows protected your PC"**. It does that for every app it doesn't know yet, and MMViewer has no paid certificate that tells Windows who made it. To go on:

1. Click **More info**.
2. Click **Run anyway**.

MMViewer needs Windows 10 or 11 (64-bit) and no administrator password.

## Building it yourself

You need Node.js and Rust. In this folder:

1. `npm install`
2. `npm run setup` downloads the playback engine into `vendor` and checks it.
3. `npm start` runs MMViewer, `npm run dist` builds the setup.

## Please note

MMViewer plays files with [mpv](https://mpv.io) (libmpv, with [FFmpeg](https://ffmpeg.org) inside), used under the LGPL, and is built with [Tauri](https://github.com/tauri-apps/tauri). Their licenses, and where the engine's source is, are in the `licenses` folder where MMViewer is installed. The engine is the file `libmpv-2.dll`; you may replace it with another build of libmpv.
