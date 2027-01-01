// The page's only way to reach the app.
const { invoke } = window.__TAURI__.core
const call = (name, args) => invoke(name, args).catch(() => undefined)

window.api = {
  ready: () => call('ready'),
  open: (names, add) => call('open', { names, add }),
  openFolder: (add) => call('open_folder', { add }),
  saveList: (name) => call('save_list', { name }),
  playItem: (index) => call('play_item', { index }),
  next: () => call('next'),
  previous: () => call('previous'),
  removeItem: (index) => call('remove_item', { index }),
  moveItem: (from, to) => call('move_item', { from, to }),
  clearList: () => call('clear_list'),
  setRepeat: (mode) => call('set_repeat', { mode }),
  setShuffle: (on) => call('set_shuffle', { on }),
  past: () => call('past'),
  pastMissing: () => call('past_missing'),
  playPast: (index) => call('play_past', { index }),
  removePast: (index) => call('remove_past', { index }),
  clearHistory: () => call('clear_history'),
  subtitle: (what, value) => call('subtitle', { what, value: String(value) }),
  openSubtitle: (names) => call('open_subtitle', { names }),
  sound: (what, value) => call('sound', { what, value: String(value) }),
  listArea: (width) => call('list_area', { width }),
  togglePlay: () => call('toggle_play'),
  seek: (to, exact) => call('seek', { to, exact }),
  jump: (by) => call('jump', { by }),
  step: (forward) => call('frame', { forward }),
  speed: (to) => call('speed', { to }),
  volume: (level) => call('volume', { level }),
  toggleMute: () => call('toggle_mute'),
  fullscreen: (on) => call('fullscreen', { on }),
  stage: (x, y, width, height) => call('stage', { x, y, width, height }),
  settings: () => call('settings'),
  setSetting: (key, value) => call('set_setting', { key, value }),
  onChange: (fn) => window.__TAURI__.event.listen('player', (e) => fn(e.payload.name, e.payload.value))
}
