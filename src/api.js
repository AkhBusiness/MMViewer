// The page's only way to reach the app.
const { invoke } = window.__TAURI__.core
const call = (name, args) => invoke(name, args).catch(() => undefined)

window.api = {
  ready: () => call('ready'),
  open: (names) => call('open', { names }),
  togglePlay: () => call('toggle_play'),
  seek: (to, exact) => call('seek', { to, exact }),
  jump: (by) => call('jump', { by }),
  step: (forward) => call('step', { forward }),
  speed: (to) => call('speed', { to }),
  volume: (level) => call('volume', { level }),
  toggleMute: () => call('toggle_mute'),
  fullscreen: (on) => call('fullscreen', { on }),
  stage: (x, y, width, height) => call('stage', { x, y, width, height }),
  settings: () => call('settings'),
  setSetting: (key, value) => call('set_setting', { key, value }),
  onChange: (fn) => window.__TAURI__.event.listen('player', (e) => fn(e.payload.name, e.payload.value))
}
