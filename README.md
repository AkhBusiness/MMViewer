<img src="icon.svg" alt="MMViewer icon" width="96" height="96">

# MMViewer

Plays video and audio on Windows. Free, without ads, in English and Arabic.

MMViewer is new. What it can do so far:

- Plays video and audio files, with play, pause, seek, volume and full screen
- Opens a file from its Open button, by dropping it on the window, or by double-click in Windows
- Keeps one window: the next file you open plays in it
- Keyboard and mouse: space, arrows, wheel, double-click and a right-click menu. **F1** shows all shortcuts
- Speed from 0.25× to 4×, one picture at a time, and jumping to a time
- Playlist: several files or a whole folder, next and previous, repeat and shuffle, drag to change the order, save and open playlists (M3U)
- When a file ends, the next one in its folder plays by itself
- Continues every file where you stopped it, and keeps a history of what you played, with search
- Subtitles: inside the video or from a file (found by itself beside the video, opened, or dropped), with size, height, color, font, bold, italic and timing. Arabic is shown right, also from old files that are not UTF-8
- Sound: choosing the audio track and the speakers, up to twice as loud, even loudness for films with quiet talk and loud action, and timing
- Picture: save or copy a picture of the video, change its shape, zoom and move it, turn it, and set brightness, contrast and color strength. HDR videos are fitted to your screen
- Window: a small window that stays on top, always on top, a window as big as the video, media keys and buttons on the taskbar. The screen stays on while a video plays
- Extras: a small picture of the place your mouse points at on the seek bar, chapters, repeating a part of the file, and a window with the details of the file
- Every keyboard shortcut can be changed (**F1**, then click a key)
- Tells you when a newer version is out
- Light and dark theme
- Remembers its window, volume and language

What comes next is in the [roadmap](ROADMAP.md).

## Installing

Windows may show **"Windows protected your PC"**. It does that for every app it doesn't know yet, and MMViewer has no paid certificate that tells Windows who made it. To go on:

1. Click **More info**.
2. Click **Run anyway**.

MMViewer needs Windows 10 or 11 (64-bit) and no administrator password.

## Opening files by double-click

MMViewer does not make itself the player for your files. To choose it, right-click a video or audio file, choose **Open with**, then **Choose another app**, pick **MMViewer** and click **Always**.

## Building it yourself

You need Node.js and Rust. In this folder:

1. `npm install`
2. `npm run setup` downloads the playback engine into `vendor` and checks it.
3. `npm start` runs MMViewer, `npm run dist` builds the setup.

## Please note

MMViewer plays files with [mpv](https://mpv.io) (libmpv, with [FFmpeg](https://ffmpeg.org) inside), used under the LGPL, and is built with [Tauri](https://github.com/tauri-apps/tauri). Their licenses, and where the engine's source is, are in the `licenses` folder where MMViewer is installed. The engine is the file `libmpv-2.dll`; you may replace it with another build of libmpv.
