const $ = (id) => document.getElementById(id)
const stage = $('stage'), seek = $('seek'), time = $('time'), volume = $('volume'), menu = $('menu')
const playBtn = $('playBtn'), muteBtn = $('muteBtn'), fullBtn = $('fullBtn'), speedBtn = $('speedBtn')

const ICONS = {
  play: 'M8 5.5v13a1 1 0 0 0 1.5.9l10.5-6.5a1 1 0 0 0 0-1.8L9.5 4.6A1 1 0 0 0 8 5.5Z',
  pause: 'M7 5h3.5v14H7zM13.5 5H17v14h-3.5z',
  sound: 'M4 9.5h3.5L12 5.5v13l-4.5-4H4zM15.5 9a4.2 4.2 0 0 1 0 6M18 6.5a7.8 7.8 0 0 1 0 11',
  muted: 'M4 9.5h3.5L12 5.5v13l-4.5-4H4zM16 9.5l5 5M21 9.5l-5 5',
  full: 'M4 9V4.5h4.5M15.5 4.5H20V9M20 15v4.5h-4.5M8.5 19.5H4V15',
  small: 'M8.5 4.5V9H4M20 9h-4.5V4.5M15.5 19.5V15H20M4 15h4.5v4.5'
}
const THEMES = [['Same as Windows', 'system'], ['Light', 'light'], ['Dark', 'dark']]
const SPEEDS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 3, 4]

// What the app last said. Nothing here is guessed by the page.
const now = { file: null, video: true, 'time-pos': 0, duration: 0, pause: false, mute: false, volume: 100, speed: 1, 'eof-reached': false }
let dragging = false
let full = false
let problem = null // kept in English, so that it can be shown again in the other language
let theme = 'system'

function clock(seconds) {
  const s = Math.max(0, Math.floor(seconds || 0))
  const two = (n) => String(n).padStart(2, '0')
  const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60
  return h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`
}
const times = (speed) => `${Number(speed.toFixed(2))}×`
const playing = () => now.file !== null

// Icons only, with the name on hover.
function tip(el, text) {
  el.title = t(text)
  el.setAttribute('aria-label', t(text))
}
function button(el, icon, text) {
  el.querySelector('path').setAttribute('d', ICONS[icon])
  tip(el, text)
}

function show() {
  $('start').hidden = playing()
  $('song').hidden = !playing() || now.video
  $('songName').textContent = now.file ?? ''
  $('message').textContent = problem ? t(problem) : ''
  $('message').hidden = !problem
  playBtn.disabled = seek.disabled = !playing()
  const stopped = !playing() || now.pause || now['eof-reached']
  button(playBtn, stopped ? 'play' : 'pause', stopped ? 'Play' : 'Pause')
  const silent = now.mute || now.volume === 0
  button(muteBtn, silent ? 'muted' : 'sound', now.mute ? 'Sound on' : 'Sound off')
  button(fullBtn, full ? 'small' : 'full', full ? 'Leave full screen' : 'Full screen')
  tip($('openBtn'), 'Open')
  tip($('settingsBtn'), 'Settings')
  tip(seek, 'Place in the file')
  tip(volume, 'Volume')
  tip(speedBtn, 'Speed')
  speedBtn.textContent = times(now.speed)
  seek.max = now.duration || 0
  if (!dragging) seek.value = now['time-pos'] || 0
  time.textContent = `${clock(dragging ? Number(seek.value) : now['time-pos'])} / ${clock(now.duration)}`
  if (document.activeElement !== volume) volume.value = now.volume
}

function changed(name, value) {
  if (name === 'dropping') return document.body.classList.toggle('dropping', value)
  if (name === 'file') {
    problem = null
  } else if (name === 'failed' || name === 'broken') {
    now.file = null
    problem = name === 'failed' ? 'This file could not be played.' : 'A part of MMViewer is missing. Install it again.'
    $('startBtn').hidden = $('hint').hidden = $('openBtn').disabled = name === 'broken'
    return show()
  }
  now[name] = value
  show()
}

// ---- What the user can do ----

// A word in the corner of the video says what a key or the wheel did.
let fading
function note(text) {
  $('note').textContent = text
  $('note').hidden = false
  clearTimeout(fading)
  fading = setTimeout(() => { $('note').hidden = true }, 1200)
}

const openFile = () => api.open(['Video and audio', 'Video', 'Audio', 'All files'].map(t))
const togglePlay = () => playing() && api.togglePlay()

function toggleMute() {
  note(t(now.mute ? 'Sound on' : 'Sound off'))
  api.toggleMute()
}

function setVolume(level) {
  now.volume = Math.min(100, Math.max(0, Math.round(level)))
  api.volume(now.volume)
  note(`${t('Volume')} ${now.volume}%`)
  show()
}

function hop(seconds) {
  if (!playing()) return
  now['time-pos'] = Math.min(now.duration || 0, Math.max(0, (now['time-pos'] || 0) + seconds))
  api.jump(seconds)
  note(`${clock(now['time-pos'])} / ${clock(now.duration)}`)
  show()
}

function setSpeed(speed) {
  now.speed = speed
  api.speed(speed)
  note(`${t('Speed')} ${times(speed)}`)
  show()
}
// The next speed of the list, above or below the one now.
function shift(direction) {
  const near = SPEEDS.reduce((best, s, i) => (Math.abs(s - now.speed) < Math.abs(SPEEDS[best] - now.speed) ? i : best), 0)
  setSpeed(SPEEDS[Math.min(SPEEDS.length - 1, Math.max(0, near + direction))])
}

function setFull(on) {
  full = on
  document.body.classList.toggle('full', on)
  api.fullscreen(on)
  wake()
  show()
}

$('openBtn').onclick = $('startBtn').onclick = openFile
playBtn.onclick = togglePlay
muteBtn.onclick = toggleMute
fullBtn.onclick = () => setFull(!full)
volume.oninput = () => setVolume(Number(volume.value))
volume.onchange = () => volume.blur()

// One jump at a time, and always the newest, so that they reach the engine in order.
let jumping = false, wanted = null
async function jump(to, exact) {
  wanted = { to, exact }
  if (jumping) return
  jumping = true
  while (wanted) {
    const next = wanted
    wanted = null
    await api.seek(next.to, next.exact)
  }
  jumping = false
}

// While dragging, the picture follows quickly. Where the user lets go, it is exact.
seek.oninput = () => {
  dragging = true
  jump(Number(seek.value), false)
  show()
}
seek.onchange = () => {
  dragging = false
  jump(Number(seek.value), true)
  seek.blur()
}

// In full screen the bar and the mouse pointer go away after a moment without moving.
let sleep
const busy = () => $('bar').matches(':hover') || !menu.hidden || document.querySelector('dialog[open]')
function wake() {
  document.body.classList.remove('idle')
  clearTimeout(sleep)
  if (full) sleep = setTimeout(() => !busy() && document.body.classList.add('idle'), 2500)
}
addEventListener('mousemove', wake)

// Tells the app where the video goes.
function place() {
  const r = stage.getBoundingClientRect(), k = devicePixelRatio
  api.stage(Math.round(r.left * k), Math.round(r.top * k), Math.round(r.width * k), Math.round(r.height * k))
}
new ResizeObserver(place).observe(stage)
addEventListener('resize', place)

// ---- Menus ----

// Items are [text, key, action, off or chosen]. Null draws a line.
function openMenu(items, x, y) {
  menu.replaceChildren(...items.map((item) => {
    if (!item) return document.createElement('hr')
    const [text, key, action, state] = item
    const b = document.createElement('button')
    b.setAttribute('role', 'menuitem')
    b.append(Object.assign(document.createElement('span'), { textContent: text }), Object.assign(document.createElement('span'), { textContent: key }))
    b.disabled = state === 'off'
    b.classList.toggle('chosen', state === 'chosen')
    b.onclick = () => {
      closeMenu()
      action()
    }
    return b
  }))
  menu.hidden = false
  // Kept inside the window, and above the point when there is no room below.
  const r = menu.getBoundingClientRect()
  menu.style.left = `${Math.max(4, Math.min(x, innerWidth - r.width - 4))}px`
  menu.style.top = `${Math.max(4, y + r.height > innerHeight - 4 ? y - r.height : y)}px`
}
function closeMenu() {
  menu.hidden = true
}

function speedMenu(x, y) {
  openMenu(SPEEDS.map((s) => [s === 1 ? `1× (${t('Normal speed')})` : times(s), '', () => setSpeed(s), s === now.speed ? 'chosen' : '']), x, y)
}

function mainMenu(x, y) {
  const off = playing() ? '' : 'off'
  const stopped = !playing() || now.pause || now['eof-reached']
  openMenu([
    [t('Open a file'), 'Ctrl+O', openFile],
    [t(stopped ? 'Play' : 'Pause'), t('Space'), togglePlay, off],
    [`${t('Speed')}: ${times(now.speed)}`, language === 'ar' ? '‹' : '›', () => speedMenu(x, y)],
    [t('Jump to a time'), 'Ctrl+G', askTime, off],
    [t(now.mute ? 'Sound on' : 'Sound off'), 'M', toggleMute],
    [t(full ? 'Leave full screen' : 'Full screen'), 'F', () => setFull(!full)],
    null,
    [t('Shortcuts'), 'F1', showKeys],
    [t('Settings'), '', () => $('settings').showModal()]
  ], x, y)
}

speedBtn.onclick = () => {
  const r = speedBtn.getBoundingClientRect()
  menu.hidden ? speedMenu(r.left, r.top) : closeMenu()
}
addEventListener('contextmenu', (e) => {
  e.preventDefault()
  if (!e.target.closest('dialog')) mainMenu(e.clientX, e.clientY)
})
addEventListener('mousedown', (e) => {
  if (!e.target.closest('#menu, #speedBtn')) closeMenu()
})
addEventListener('blur', closeMenu)
// A click on a button of the bar leaves the keys with the player, not with that button.
$('bar').addEventListener('mousedown', (e) => e.target.closest('button') && e.preventDefault())

// ---- Jump to a time ----

// "1:23:45", "12:30" or "90" (seconds), also in Arabic digits. Null when it is none of these.
function readTime(text) {
  const plain = text.trim().replace(/[٠-٩]/g, (d) => '٠١٢٣٤٥٦٧٨٩'.indexOf(d))
  if (!/^\d+(:\d{1,2}){0,2}$/.test(plain)) return null
  return plain.split(':').reduce((sum, part) => sum * 60 + Number(part), 0)
}

function askTime() {
  if (!playing()) return
  $('jumpTime').value = clock(now['time-pos'])
  $('jumpHint').textContent = ''
  $('jumpTo').showModal()
  $('jumpTime').select()
}
$('jumpForm').onsubmit = (e) => {
  const to = readTime($('jumpTime').value)
  const wrong = to === null ? 'Write a time like 1:23:45 or 12:30.' : to > (now.duration || 0) ? 'The file is shorter than that.' : null
  if (wrong) {
    e.preventDefault()
    $('jumpHint').textContent = t(wrong)
    return
  }
  jump(to, true)
}
$('jumpCancel').onclick = () => $('jumpTo').close()

// ---- Keyboard and mouse ----

// Keys are known by their place on the keyboard, so they work while the keyboard is set to Arabic.
const KEYS = {
  Space: [togglePlay],
  ArrowLeft: [() => hop(-5), () => hop(-30)],
  ArrowRight: [() => hop(5), () => hop(30)],
  ArrowUp: [() => setVolume(now.volume + 5)],
  ArrowDown: [() => setVolume(now.volume - 5)],
  KeyM: [toggleMute],
  KeyF: [() => setFull(!full)],
  Equal: [() => shift(1)],
  NumpadAdd: [() => shift(1)],
  Minus: [() => shift(-1)],
  NumpadSubtract: [() => shift(-1)],
  Backspace: [() => setSpeed(1)],
  Period: [() => playing() && api.step(true)],
  Comma: [() => playing() && api.step(false)],
  F1: [showKeys],
  KeyG: [null, askTime],
  KeyO: [null, openFile]
}
// Holding these down does nothing more.
const ONCE = ['Space', 'KeyM', 'KeyF', 'Backspace', 'F1', 'KeyG', 'KeyO']

addEventListener('keydown', (e) => {
  if (document.querySelector('dialog[open]') || e.altKey || e.metaKey) return
  if (e.code === 'Escape') return menu.hidden ? full && setFull(false) : closeMenu()
  // A button or slider reached with Tab keeps its own keys.
  const at = document.activeElement
  if (at?.tagName === 'BUTTON' && (e.code === 'Space' || e.code === 'Enter')) return
  if (at?.tagName === 'INPUT' && e.code.startsWith('Arrow')) return
  const action = KEYS[e.code]?.[e.ctrlKey ? 1 : 0]
  if (!action) return
  e.preventDefault()
  closeMenu()
  if (!(e.repeat && ONCE.includes(e.code))) action()
})

stage.addEventListener('dblclick', (e) => {
  if (!e.target.closest('button')) setFull(!full)
})

// One notch of the wheel is 100. A touchpad sends many small parts, which are added up.
let turned = 0
addEventListener('wheel', (e) => {
  if (e.target.closest('dialog, #menu') || e.ctrlKey) return
  turned += e.deltaY
  const notches = Math.trunc(turned / 100)
  if (!notches) return
  turned -= notches * 100
  setVolume(now.volume - notches * 5)
}, { passive: true })

// ---- List of shortcuts ----

// Words starting with ~ are plain text between the keys.
const SHORTCUTS = [
  [['Space'], 'Play or pause'],
  [['←', '→'], 'Back or forward 5 seconds'],
  [['Ctrl', '←', '→'], 'Back or forward 30 seconds'],
  [['↑', '↓', '~or', 'Mouse wheel'], 'Volume'],
  [['M'], 'Sound on or off'],
  [['+', '−'], 'Faster or slower'],
  [['Backspace'], 'Normal speed'],
  [['.', ','], 'One picture forward or back'],
  [['Ctrl', 'G'], 'Jump to a time'],
  [['F', '~or', 'Double-click'], 'Full screen'],
  [['Esc'], 'Leave full screen, close a menu'],
  [['Ctrl', 'O'], 'Open a file'],
  [['Right-click'], 'Menu'],
  [['F1'], 'This list']
]

function showKeys() {
  $('keyList').replaceChildren(...SHORTCUTS.map(([keys, what]) => {
    const row = document.createElement('tr')
    const combo = Object.assign(document.createElement('span'), { className: 'combo' })
    for (const key of keys) {
      combo.append(key.startsWith('~') ? ` ${t(key.slice(1))} ` : Object.assign(document.createElement('kbd'), { textContent: t(key) }), ' ')
    }
    row.append(document.createElement('td'), Object.assign(document.createElement('td'), { textContent: t(what) }))
    row.firstChild.append(combo)
    return row
  }))
  if (!$('keys').open) $('keys').showModal()
}
$('keysClose').onclick = () => $('keys').close()

// ---- Settings ----

function setTheme(name) {
  theme = name
  // Empty follows Windows. The title bar is changed by the app itself.
  document.documentElement.style.colorScheme = name === 'system' ? '' : name
}

function setLanguage(code) {
  language = code
  translatePage()
  $('language').value = code
  $('theme').replaceChildren(...THEMES.map(([text, value]) => new Option(t(text), value)))
  $('theme').value = theme
  show()
}

$('settingsBtn').onclick = () => $('settings').showModal()
$('closeBtn').onclick = () => $('settings').close()
$('language').onchange = () => {
  setLanguage($('language').value)
  api.setSetting('language', language)
}
$('theme').onchange = () => {
  setTheme($('theme').value)
  api.setSetting('theme', theme)
}

// The first time, the user chooses the language before anything else.
$('welcome').addEventListener('cancel', (e) => e.preventDefault())
for (const b of $('welcome').querySelectorAll('button')) {
  b.onclick = () => {
    setLanguage(b.dataset.language)
    api.setSetting('language', language)
    $('welcome').close()
  }
}

async function begin() {
  const kept = (await api.settings()) ?? {}
  if (THEMES.some(([, value]) => value === kept.theme)) setTheme(kept.theme)
  $('version').textContent = kept.version ?? ''
  setLanguage(kept.language === 'ar' ? 'ar' : 'en')
  if (kept.language !== 'ar' && kept.language !== 'en') $('welcome').showModal()
  await api.onChange(changed)
  api.ready()
}
begin()
