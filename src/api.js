// The page's only way to reach the app.
const { invoke } = window.__TAURI__.core
const call = (name, args) => invoke(name, args).catch(() => {})

window.api = {
  ready: () => call('ready'),
  open: () => call('open'),
  togglePlay: () => call('toggle_play'),
  seek: (to, exact) => call('seek', { to, exact }),
  volume: (level) => call('volume', { level }),
  toggleMute: () => call('toggle_mute'),
  fullscreen: (on) => call('fullscreen', { on }),
  stage: (x, y, width, height) => call('stage', { x, y, width, height }),
  onChange: (fn) => window.__TAURI__.event.listen('player', (e) => fn(e.payload.name, e.payload.value))
}
