const $ = (id) => document.getElementById(id)
const stage = $('stage'), seek = $('seek'), time = $('time'), volume = $('volume'), menu = $('menu'), side = $('side')
const playBtn = $('playBtn'), muteBtn = $('muteBtn'), fullBtn = $('fullBtn'), speedBtn = $('speedBtn')

const ICONS = {
  play: 'M8 5.5v13a1 1 0 0 0 1.5.9l10.5-6.5a1 1 0 0 0 0-1.8L9.5 4.6A1 1 0 0 0 8 5.5Z',
  pause: 'M7 5h3.5v14H7zM13.5 5H17v14h-3.5z',
  sound: 'M4 9.5h3.5L12 5.5v13l-4.5-4H4zM15.5 9a4.2 4.2 0 0 1 0 6M18 6.5a7.8 7.8 0 0 1 0 11',
  muted: 'M4 9.5h3.5L12 5.5v13l-4.5-4H4zM16 9.5l5 5M21 9.5l-5 5',
  full: 'M4 9V4.5h4.5M15.5 4.5H20V9M20 15v4.5h-4.5M8.5 19.5H4V15',
  small: 'M8.5 4.5V9H4M20 9h-4.5V4.5M15.5 19.5V15H20M4 15h4.5v4.5',
  repeat: 'M6 9V8a2 2 0 0 1 2-2h10M15.5 3.5 18 6l-2.5 2.5M18 15v1a2 2 0 0 1-2 2H6M8.5 20.5 6 18l2.5-2.5',
  repeatOne: 'M6 9V8a2 2 0 0 1 2-2h10M15.5 3.5 18 6l-2.5 2.5M18 15v1a2 2 0 0 1-2 2H6M8.5 20.5 6 18l2.5-2.5M11 10.6l1.5-.8v4.6'
}
const REPEATS = { off: 'Repeat: off', all: 'Repeat: the whole list', one: 'Repeat: this file' }
const THEMES = [['Same as Windows', 'system'], ['Light', 'light'], ['Dark', 'dark']]
const SPEEDS = [0.25, 0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 3, 4]

// What the app last said. Nothing here is guessed by the page.
const now = { file: null, video: true, 'time-pos': 0, duration: 0, pause: false, mute: false, volume: 100, speed: 1, 'eof-reached': false, 'sub-delay': 0, 'sub-scale': 1, 'sub-pos': 100, 'audio-delay': 0, 'video-zoom': 0, 'video-rotate': 0, 'video-pan-x': 0, 'video-pan-y': 0, brightness: 0, contrast: 0, saturation: 0, 'ab-loop-a': null, 'ab-loop-b': null, chapter: null }
let dragging = false
let full = false
// The small window on top, and whether the window stays above all others.
let small = false
let above = false
let problem = null // kept in English, so that it can be shown again in the other language
let theme = 'system'
// The playlist as the app last told it, and the row the user clicked.
let list = { names: [], now: null, repeat: 'off', shuffle: false }
let picked = null
// The half of the left panel that shows: 'list' or 'past'. And what was played, newest first.
let tab = 'list'
const TABS = { list: 'Playlist', past: 'History', subs: 'Subtitles', sound: 'Sound', picture: 'Picture' }
// The subtitle and sound tracks of the file, and how the subtitles look.
let tracks = []
let subColor = '#FFFFFF'
let subLetters = 'auto'
// The look of the subtitle text, and the fonts of this PC.
const subText = { font: 'Segoe UI', bold: false, italic: false, outline: 1.65, box: false }
let fonts = []
// Where the sound can go, and whether loud and quiet parts are evened out.
let devices = { all: [], chosen: 'auto' }
let even = false
// The shape given to the picture ('no' is its own), and whether the video is HDR.
let shape = 'no'
// Where the chapters of the file begin: [{ title, time }].
let chapters = []
let hdr = false
let past = []
let missing = new Set()
let pickedPast = null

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
  playBtn.disabled = seek.disabled = $('prevBtn').disabled = $('nextBtn').disabled = !playing()
  const stopped = !playing() || now.pause || now['eof-reached']
  button(playBtn, stopped ? 'play' : 'pause', stopped ? 'Play' : 'Pause')
  const silent = now.mute || now.volume === 0
  button(muteBtn, silent ? 'muted' : 'sound', now.mute ? 'Sound on' : 'Sound off')
  button(fullBtn, full ? 'small' : 'full', full ? 'Leave full screen' : 'Full screen')
  tip($('smallBtn'), small ? 'Leave the small window' : 'Small window on top')
  $('smallBtn').setAttribute('aria-pressed', String(small))
  tip($('openBtn'), 'Open')
  tip($('settingsBtn'), 'Settings')
  tip(seek, 'Place in the file')
  tip(volume, 'Volume')
  tip(speedBtn, 'Speed')
  tip($('prevBtn'), 'Previous')
  tip($('nextBtn'), 'Next')
  tip($('listBtn'), 'Playlist')
  $('listBtn').setAttribute('aria-pressed', String(!side.hidden))
  tip($('addBtn'), 'Add files')
  tip($('addFolderBtn'), 'Add a folder')
  tip($('shuffleBtn'), list.shuffle ? 'Shuffle: on' : 'Shuffle: off')
  $('shuffleBtn').setAttribute('aria-pressed', String(list.shuffle))
  button($('repeatBtn'), list.repeat === 'one' ? 'repeatOne' : 'repeat', REPEATS[list.repeat])
  $('repeatBtn').setAttribute('aria-pressed', String(list.repeat !== 'off'))
  tip($('saveBtn'), 'Save the playlist')
  tip($('clearBtn'), 'Clear the playlist')
  tip($('forgetBtn'), 'Clear history')
  $('search').placeholder = t('Search')
  speedBtn.textContent = times(now.speed)
  seek.max = now.duration || 0
  if (!dragging) seek.value = now['time-pos'] || 0
  time.textContent = `${clock(dragging ? Number(seek.value) : now['time-pos'])} / ${clock(now.duration)}`
  if (document.activeElement !== volume) volume.value = Math.min(100, now.volume)
}

function changed(name, value) {
  if (name === 'dropping') {
    document.body.classList.toggle('drop-video', value === 'video')
    return document.body.classList.toggle('drop-list', value === 'list')
  }
  if (name === 'list') {
    list = value
    return showList()
  }
  if (name === 'history') return loadPast()
  if (name === 'chapters') {
    chapters = value ?? []
    return showMarks()
  }
  if (name === 'tracks') {
    tracks = value
    showSound()
    return showSubs()
  }
  if (name === 'speakers') {
    devices = value
    return showSound()
  }
  if (name === 'continued') return note(`${t('Continued from')} ${clock(value)}`, 3000)
  if (name === 'hdr') {
    hdr = value
    return showPicture()
  }
  if (name === 'file') {
    problem = null
    shape = 'no'
  } else if (name === 'failed' || name === 'broken') {
    now.file = null
    problem = name === 'failed' ? 'This file could not be played.' : 'A part of MMViewer is missing. Install it again.'
    $('startBtn').hidden = $('hint').hidden = $('openBtn').disabled = name === 'broken'
    return show()
  }
  // What the user has just changed here is newer than what the app still reports of it.
  if (Date.now() - (touched[name] ?? 0) < 700) return
  now[name] = value
  if (name.startsWith('sub-')) showSubs()
  if (name === 'audio-delay' || name === 'volume') showSound()
  if (name in LOOKS || name.startsWith('video-')) showPicture()
  if (name === 'duration' || name.startsWith('ab-loop')) showMarks()
  show()
}
// When the user last changed a value here, by its name.
const touched = {}
function change(name, value) {
  now[name] = value
  touched[name] = Date.now()
}

// ---- What the user can do ----

// A word in the corner of the video says what a key or the wheel did.
let fading
function note(text, stays = 1200) {
  $('note').textContent = text
  $('note').hidden = false
  clearTimeout(fading)
  fading = setTimeout(() => { $('note').hidden = true }, stays)
}

const KINDS = ['Video and audio', 'Video', 'Audio', 'Playlists', 'All files']
const openFile = () => api.open(KINDS.map(t), false)
const togglePlay = () => playing() && api.togglePlay()

function toggleMute() {
  note(t(now.mute ? 'Sound on' : 'Sound off'))
  api.toggleMute()
}

function setVolume(level) {
  // Up to twice as loud. Going up, it stops at 100 first.
  const stop = now.volume < 100 && level > 100 ? 100 : level
  change('volume', Math.min(200, Math.max(0, Math.round(stop))))
  api.volume(now.volume)
  note(`${t('Volume')} ${now.volume}%`)
  showSound()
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
  change('speed', speed)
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
  if (small) return
  full = on
  document.body.classList.toggle('full', on)
  api.fullscreen(on)
  reportSide()
  wake()
  show()
}

$('openBtn').onclick = $('startBtn').onclick = openFile
playBtn.onclick = togglePlay
muteBtn.onclick = toggleMute
fullBtn.onclick = () => setFull(!full)

// The small window: only the picture, above all other windows. The bar shows while the mouse is on it.
function setSmall(on) {
  if (full) setFull(false)
  small = on
  closeMenu()
  document.body.classList.toggle('small', on)
  api.small(on)
  reportSide()
  wake()
  show()
}
$('smallBtn').onclick = () => setSmall(!small)

function setTop(on) {
  above = on
  api.onTop(on)
  note(t(on ? 'Always on top: on' : 'Always on top: off'))
}
// As big as the video, or as big as fits on the screen.
function fitWindow() {
  if (full || small || !playing()) return
  const r = stage.getBoundingClientRect()
  api.fitWindow(innerWidth - r.width, innerHeight - r.height)
}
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
  if (full || small) sleep = setTimeout(() => !busy() && document.body.classList.add('idle'), 2500)
}
addEventListener('mousemove', wake)

// Tells the app where the video goes.
function place() {
  const r = stage.getBoundingClientRect(), k = devicePixelRatio
  api.stage(Math.round(r.left * k), Math.round(r.top * k), Math.round(r.width * k), Math.round(r.height * k))
}
new ResizeObserver(place).observe(stage)
addEventListener('resize', place)

// ---- Playlist ----

const rows = () => [...$('items').children]
const rowOf = (el) => rows().indexOf(el?.closest?.('#items li'))

function markRows() {
  rows().forEach((li, i) => {
    li.classList.toggle('playing', i === list.now)
    li.classList.toggle('picked', i === picked)
    li.classList.toggle('target', Boolean(pull?.moved) && i === pull.to && pull.to !== pull.from)
    li.classList.toggle('below', Boolean(pull) && pull.to > pull.from)
  })
}

let shownNow = null
function showList() {
  if (picked !== null && picked >= list.names.length) picked = null
  $('items').replaceChildren(...list.names.map((text) => Object.assign(document.createElement('li'), { textContent: text, title: text, dir: 'auto' })))
  markRows()
  if (list.now !== shownNow) rows()[list.now]?.scrollIntoView({ block: 'nearest' })
  shownNow = list.now
  show()
}

// Tells the app how wide the playlist is, so that it knows where a drop lands.
function reportSide() {
  api.listArea(Math.round(side.getBoundingClientRect().width * devicePixelRatio))
}
function showTab() {
  for (const [name, text] of Object.entries(TABS)) {
    $(`${name}Pane`).hidden = tab !== name
    $(`tab-${name}`).setAttribute('aria-selected', String(tab === name))
    tip($(`tab-${name}`), text)
  }
  $('tabName').textContent = t(TABS[tab])
}
function setList(open, keep = true) {
  side.hidden = !open
  if (keep) api.setSetting('list', open ? (tab === 'list' ? 'open' : tab) : 'closed')
  showTab()
  reportSide()
  show()
}
// Shows this half of the panel. Asked for again while it shows, the panel closes.
function openTab(name) {
  if (full || small) return
  if (!side.hidden && tab === name) return setList(false)
  tab = name
  setList(true)
}
for (const name of Object.keys(TABS)) $(`tab-${name}`).onclick = () => tab !== name && openTab(name)

$('listBtn').onclick = () => setList(side.hidden)
$('prevBtn').onclick = () => api.previous()
$('nextBtn').onclick = () => api.next()
$('addBtn').onclick = () => api.open(KINDS.map(t), true)
$('addFolderBtn').onclick = () => api.openFolder(true)
$('shuffleBtn').onclick = () => api.setShuffle(!list.shuffle)
$('repeatBtn').onclick = () => api.setRepeat({ off: 'all', all: 'one', one: 'off' }[list.repeat])
$('saveBtn').onclick = async () => (await api.saveList(t('Playlist'))) === false && note(t('The playlist could not be saved.'))
$('clearBtn').onclick = () => api.clearList()

// A click picks a row, a double-click plays it, and dragging moves it to another place.
let pull = null
$('items').addEventListener('mousedown', (e) => {
  const from = rowOf(e.target)
  if (from < 0) return
  picked = from
  if (e.button === 0) pull = { from, to: from, y: e.clientY, moved: false }
  markRows()
})
addEventListener('mousemove', (e) => {
  if (!pull || (!pull.moved && Math.abs(e.clientY - pull.y) < 6)) return
  pull.moved = true
  const over = rowOf(document.elementFromPoint(e.clientX, e.clientY))
  if (over >= 0) pull.to = over
  markRows()
})
addEventListener('mouseup', () => {
  if (pull?.moved && pull.to !== pull.from) {
    picked = pull.to
    api.moveItem(pull.from, pull.to)
  }
  pull = null
  markRows()
})
$('items').addEventListener('dblclick', (e) => rowOf(e.target) >= 0 && api.playItem(rowOf(e.target)))

// ---- Subtitles ----

const COLORS = [['White', '#FFFFFF'], ['Yellow', '#FFE94A'], ['Green', '#7CFC8A'], ['Light blue', '#7FE7FF']]
const LETTERS = [['Found by itself', 'auto'], ['Arabic', 'cp1256'], ['Western', 'cp1252']]
// Files name some languages in an older way.
const OLD_CODES = { ger: 'de', fre: 'fr', chi: 'zh', per: 'fa', dut: 'nl', may: 'ms', gre: 'el', cze: 'cs', rum: 'ro', ice: 'is', arm: 'hy', alb: 'sq' }

function languageName(code) {
  try {
    return new Intl.DisplayNames([language], { type: 'language' }).of(OLD_CODES[code] ?? code) ?? code
  } catch {
    return code
  }
}
// A subtitle file is known by its name, a track inside the video by its title or language.
function trackName(track, place) {
  if (track.file) return track.file
  const spoken = track.language && track.language !== 'und' ? languageName(track.language) : ''
  if (track.title && spoken) return `${track.title} (${spoken})`
  return track.title || spoken || t('Track {n}', { n: place + 1 })
}
const subs = () => tracks.filter((track) => track.kind === 'sub')
const seconds = (amount) => `${amount > 0 ? '+' : ''}${amount.toFixed(1)} s`

function choice(text, chosen, action) {
  const b = Object.assign(document.createElement('button'), { textContent: text, title: text, dir: 'auto', onclick: action })
  b.setAttribute('role', 'radio')
  b.setAttribute('aria-checked', String(chosen))
  return b
}

function showSubs() {
  const all = subs()
  $('subTracks').replaceChildren(...(all.length
    ? [choice(t('Off'), !all.some((track) => track.chosen), () => pickSub('no')), ...all.map((track, i) => choice(trackName(track, i), track.chosen, () => pickSub(track.id)))]
    : [Object.assign(document.createElement('p'), { textContent: t('This file has no subtitles.') })]))
  $('subFileBtn').disabled = !playing()
  if (document.activeElement !== $('subSize')) $('subSize').value = now['sub-scale']
  if (document.activeElement !== $('subPlace')) $('subPlace').value = 100 - now['sub-pos']
  $('subDelay').textContent = seconds(now['sub-delay'] || 0)
  tip($('subEarlier'), 'Earlier')
  tip($('subLater'), 'Later')
  $('subColors').replaceChildren(...COLORS.map(([text, color]) => {
    const b = Object.assign(document.createElement('button'), { className: 'swatch', title: t(text), onclick: () => {
      subColor = color
      api.subtitle('color', color)
      showSubs()
    } })
    b.style.background = color
    b.setAttribute('aria-label', t(text))
    b.setAttribute('aria-pressed', String(color === subColor))
    return b
  }))
  $('subLetters').replaceChildren(...LETTERS.map(([text, value]) => new Option(t(text), value)))
  $('subLetters').value = subLetters
  // Every font's name is written in that font.
  if ($('subFont').options.length !== fonts.length) {
    $('subFont').replaceChildren(...fonts.map((font) => {
      const option = new Option(font, font)
      option.style.fontFamily = `"${font}"`
      return option
    }))
  }
  $('subFont').value = subText.font
  for (const [id, kind, text] of [['subBold', 'bold', 'Bold'], ['subItalic', 'italic', 'Italic']]) {
    tip($(id), text)
    $(id).setAttribute('aria-pressed', String(subText[kind]))
  }
  if (document.activeElement !== $('subOutline')) $('subOutline').value = subText.outline
  $('subBox').checked = subText.box
}

// One thing about the look of the text. It is shown at once and kept for the next time.
function setText(kind, value) {
  subText[kind] = value
  api.subtitle(kind, typeof value === 'boolean' ? (value ? 'on' : 'off') : value)
  showSubs()
}
$('subFont').onchange = () => {
  setText('font', $('subFont').value)
  $('subFont').blur()
}
$('subBold').onclick = () => setText('bold', !subText.bold)
$('subItalic').onclick = () => setText('italic', !subText.italic)
$('subOutline').oninput = () => setText('outline', Number($('subOutline').value))
$('subOutline').onchange = () => $('subOutline').blur()
$('subBox').onchange = () => {
  setText('box', $('subBox').checked)
  $('subBox').blur()
}

function pickSub(id) {
  for (const track of subs()) track.chosen = track.id === id
  api.subtitle('track', id)
  showSubs()
}
function toggleSubs() {
  const all = subs()
  if (!all.length) return note(t('This file has no subtitles.'))
  if (all.some((track) => track.chosen)) {
    pickSub('no')
    return note(t('Subtitles: off'))
  }
  pickSub(all[0].id)
  note(`${t('Subtitles')}: ${trackName(all[0], 0)}`)
}
function shiftSubs(by) {
  change('sub-delay', Math.round(((now['sub-delay'] || 0) + by) * 10) / 10)
  api.subtitle('delay', now['sub-delay'])
  note(`${t('Subtitle timing')}: ${seconds(now['sub-delay'])}`)
  showSubs()
}
const openSubtitle = () => playing() && api.openSubtitle([t('Subtitles'), t('All files')])

$('subFileBtn').onclick = openSubtitle
$('subSize').oninput = () => api.subtitle('size', $('subSize').value)
$('subPlace').oninput = () => api.subtitle('place', 100 - $('subPlace').value)
$('subSize').onchange = $('subPlace').onchange = (e) => e.target.blur()
$('subEarlier').onclick = () => shiftSubs(-0.1)
$('subLater').onclick = () => shiftSubs(0.1)
$('subReset').onclick = () => shiftSubs(-(now['sub-delay'] || 0))
$('subLetters').onchange = () => {
  subLetters = $('subLetters').value
  api.subtitle('letters', subLetters)
  $('subLetters').blur()
}

function subsMenu(x, y) {
  const all = subs()
  openMenu([
    [t('Off'), hint('subsOnOff'), () => pickSub('no'), all.some((track) => track.chosen) ? '' : 'chosen'],
    ...all.map((track, i) => [trackName(track, i), '', () => pickSub(track.id), track.chosen ? 'chosen' : '']),
    null,
    [t('Open a subtitle file'), '', openSubtitle, playing() ? '' : 'off'],
    [t('More'), hint('subs'), () => (side.hidden || tab !== 'subs') && openTab('subs'), full ? 'off' : '']
  ], x, y)
}

// ---- Sound ----

const sounds = () => tracks.filter((track) => track.kind === 'audio')

function showSound() {
  const all = sounds()
  $('soundTracks').replaceChildren(...(all.length || !playing()
    ? all.map((track, i) => choice(trackName(track, i), track.chosen, () => pickSound(track.id)))
    : [Object.assign(document.createElement('p'), { textContent: t('This file has no sound.') })]))
  $('speakers').replaceChildren(...(devices.all ?? []).map((one) => new Option(one.name === 'auto' ? t('Same as Windows') : one.description, one.name)))
  $('speakers').value = devices.chosen ?? 'auto'
  if (document.activeElement !== $('loud')) $('loud').value = now.volume
  $('loudText').textContent = `${Math.round(now.volume)}%`
  $('even').checked = even
  $('soundDelay').textContent = seconds(now['audio-delay'] || 0)
  tip($('soundEarlier'), 'Earlier')
  tip($('soundLater'), 'Later')
}

function pickSound(id) {
  for (const track of sounds()) track.chosen = track.id === id
  api.sound('track', id)
  showSound()
}
function shiftSound(by) {
  change('audio-delay', Math.round(((now['audio-delay'] || 0) + by) * 10) / 10)
  api.sound('delay', now['audio-delay'])
  note(`${t('Sound timing')}: ${seconds(now['audio-delay'])}`)
  showSound()
}

$('speakers').onchange = () => {
  api.sound('speakers', $('speakers').value)
  $('speakers').blur()
}
$('loud').oninput = () => {
  change('volume', Number($('loud').value))
  api.volume(now.volume)
  showSound()
  show()
}
$('loud').onchange = () => $('loud').blur()
$('even').onchange = () => {
  even = $('even').checked
  api.sound('even', even ? 'on' : 'off')
  $('even').blur()
}
$('soundEarlier').onclick = () => shiftSound(-0.1)
$('soundLater').onclick = () => shiftSound(0.1)
$('soundReset').onclick = () => shiftSound(-(now['audio-delay'] || 0))

function soundMenu(x, y) {
  openMenu([
    ...sounds().map((track, i) => [trackName(track, i), '', () => pickSound(track.id), track.chosen ? 'chosen' : '']),
    null,
    [t('More'), hint('sound'), () => (side.hidden || tab !== 'sound') && openTab('sound'), full ? 'off' : '']
  ], x, y)
}

// ---- Repeating a part, chapters, and the preview over the seek bar ----

const chapterName = (index) => (chapters[index]?.title && chapters[index].title !== '(unnamed)' ? chapters[index].title : t('Chapter {n}', { n: index + 1 }))
const chapterAt = (time) => chapters.findLastIndex((chapter) => chapter.time <= time + 0.01)

// Small lines where chapters begin, and a colored line for the part that repeats.
function showMarks() {
  const all = now.duration || 0
  const place = (time) => `${Math.min(100, Math.max(0, (time / all) * 100))}%`
  const marks = []
  if (all > 0) {
    for (const chapter of chapters) {
      if (chapter.time > 0.5) marks.push(Object.assign(document.createElement('i'), { style: `left: ${place(chapter.time)}` }))
    }
    const [from, to] = [now['ab-loop-a'], now['ab-loop-b']]
    if (from !== null) {
      const part = document.createElement('b')
      part.style.left = place(Math.min(from, to ?? from))
      if (to !== null) part.style.width = place(Math.abs(to - from))
      marks.push(part)
    }
  }
  $('marks').replaceChildren(...marks)
}

function partStart() {
  if (!playing()) return
  api.repeatPart('a')
  note(`${t('The part starts at')} ${clock(now['time-pos'])}`, 2000)
}
function partEnd() {
  if (!playing()) return
  api.repeatPart('b')
  note(`${t('Repeating')}: ${clock(now['ab-loop-a'] ?? 0)} – ${clock(now['time-pos'])}`, 2000)
}
function partOff() {
  api.repeatPart('off')
  note(t('The part is no longer repeated.'), 2000)
}
function toChapter(by) {
  const to = (now.chapter ?? -1) + by
  if (playing() && to >= 0 && to < chapters.length) {
    api.chapter(to)
    note(chapterName(to), 2000)
  }
}
function chapterMenu(x, y) {
  openMenu(chapters.map((chapter, i) => [chapterName(i), clock(chapter.time), () => api.chapter(i), i === now.chapter ? 'chosen' : '']), x, y)
}

// While the mouse is on the seek bar, a small picture shows what is there. One picture is asked
// for at a time, and always for the newest place.
let peeking = false, peekWanted = null
async function peek(time, x) {
  const inside = chapterAt(time)
  $('peekText').textContent = clock(time) + (inside >= 0 ? ` · ${chapterName(inside)}` : '')
  const box = $('peek')
  box.hidden = false
  const wide = box.offsetWidth
  box.style.left = `${Math.max(4, Math.min(x - wide / 2, innerWidth - wide - 4))}px`
  box.style.bottom = `${innerHeight - seek.getBoundingClientRect().top + 6}px`
  peekWanted = time
  if (peeking) return
  peeking = true
  while (peekWanted !== null) {
    const at = peekWanted
    peekWanted = null
    const bytes = new Uint8Array((await api.preview(at)) ?? [])
    const picture = $('peekPicture')
    picture.hidden = bytes.length <= 8
    if (bytes.length > 8) {
      const sizes = new DataView(bytes.buffer)
      picture.width = sizes.getUint32(0, true)
      picture.height = sizes.getUint32(4, true)
      picture.getContext('2d').putImageData(new ImageData(new Uint8ClampedArray(bytes.buffer, 8), picture.width, picture.height), 0, 0)
    }
  }
  peeking = false
}
seek.addEventListener('mousemove', (e) => {
  if (!playing() || !now.duration) return
  const r = seek.getBoundingClientRect()
  // The knob is 16 wide, so the bar itself starts and ends 8 inside.
  peek(Math.min(1, Math.max(0, (e.clientX - r.left - 8) / (r.width - 16))) * now.duration, e.clientX)
})
seek.addEventListener('mouseleave', () => {
  peekWanted = null
  $('peek').hidden = true
})

// ---- File details ----

const KINDS_OF_VIDEO = { h264: 'H.264', hevc: 'H.265 (HEVC)', av1: 'AV1', vp9: 'VP9', vp8: 'VP8', mpeg4: 'MPEG-4', mpeg2video: 'MPEG-2', wmv3: 'WMV', vc1: 'VC-1' }
const KINDS_OF_SOUND = { aac: 'AAC', mp3: 'MP3', ac3: 'Dolby Digital', eac3: 'Dolby Digital Plus', dts: 'DTS', flac: 'FLAC', opus: 'Opus', vorbis: 'Vorbis', truehd: 'Dolby TrueHD', pcm_s16le: 'PCM', wmav2: 'WMA' }

async function showDetails() {
  const file = await api.details()
  if (!file) return
  const size = file.size >= 1024 ** 3 ? t('{n} GB', { n: (file.size / 1024 ** 3).toFixed(2) }) : t('{n} MB', { n: (file.size / 1024 ** 2).toFixed(1) })
  const video = file.video && [
    KINDS_OF_VIDEO[file.video.kind] ?? (file.video.kind ?? '').toUpperCase(),
    `${file.video.wide} × ${file.video.high}`,
    file.video.rate ? t('{n} a second', { n: Number(file.video.rate.toFixed(2)) }) : '',
    file.video.hdr ? 'HDR' : ''
  ].filter(Boolean).join(', ')
  const channels = { 1: t('Mono'), 2: t('Stereo'), 6: '5.1', 8: '7.1' }
  const sound = file.sound && [
    KINDS_OF_SOUND[file.sound.kind] ?? (file.sound.kind ?? '').toUpperCase(),
    channels[file.sound.channels] ?? t('{n} channels', { n: file.sound.channels }),
    file.sound.rate ? `${file.sound.rate / 1000} kHz` : '',
    file.sounds > 1 ? t('{n} tracks', { n: file.sounds }) : ''
  ].filter(Boolean).join(', ')
  const rows = [
    ['Name', file.name], ['Folder', file.folder], ['Size', file.size ? size : ''], ['Length', clock(file.length)],
    ['Kind of file', (file.kind ?? '').split(',')[0].toUpperCase()], ['Video', video || t('None')], ['Sound', sound || t('None')],
    ['Subtitles', file.subtitles ? String(file.subtitles) : t('None')]
  ]
  $('facts').replaceChildren(...rows.filter(([, value]) => value).map(([name, value]) => {
    const row = document.createElement('tr')
    row.append(Object.assign(document.createElement('td'), { textContent: t(name) }), Object.assign(document.createElement('td'), { textContent: value }))
    return row
  }))
  if (!$('about').open) $('about').showModal()
}
$('aboutClose').onclick = () => $('about').close()

function playMenu(x, y) {
  const off = playing() ? '' : 'off'
  openMenu([
    [`${t('Speed')}: ${times(now.speed)}`, language === 'ar' ? '‹' : '›', () => speedMenu(x, y)],
    [t('Jump to a time'), hint('jump'), askTime, off],
    [t('Chapters'), language === 'ar' ? '‹' : '›', () => chapterMenu(x, y), chapters.length ? '' : 'off'],
    null,
    [t('Start of the part here'), hint('partStart'), partStart, off],
    [t('End of the part here'), hint('partEnd'), partEnd, off],
    [t('Stop repeating the part'), hint('partOff'), partOff, now['ab-loop-a'] === null ? 'off' : '']
  ], x, y)
}

// ---- Picture ----

const SHAPES = [['Original', 'no'], ['16:9', '16:9'], ['4:3', '4:3'], ['2.35:1', '2.35:1'], ['1:1', '1:1']]
// The sliders, and what the app calls what they change.
const LOOKS = { brightness: 'brightness', contrast: 'contrast', saturation: 'color' }
const zoomed = () => 2 ** (now['video-zoom'] || 0)

function showPicture() {
  $('hdr').hidden = !hdr || !playing()
  $('shapes').replaceChildren(...SHAPES.map(([text, value]) => {
    const b = Object.assign(document.createElement('button'), { textContent: t(text), onclick: () => setShape(value) })
    b.setAttribute('aria-pressed', String(value === shape))
    return b
  }))
  if (document.activeElement !== $('zoom')) $('zoom').value = zoomed()
  $('zoomText').textContent = `${Math.round(zoomed() * 100)}%`
  $('turnText').textContent = `${now['video-rotate'] || 0}°`
  for (const name of Object.keys(LOOKS)) if (document.activeElement !== $(name)) $(name).value = now[name] || 0
  tip($('shotsBtn'), 'Open the folder of saved pictures')
  tip($('turnBtn'), 'Turn')
  document.body.classList.toggle('zoomed', zoomed() > 1.01 && playing() && now.video)
}

function setShape(value) {
  shape = value
  api.picture('shape', value)
  showPicture()
}
function setZoom(factor) {
  const zoom = Math.min(4, Math.max(0.5, factor))
  change('video-zoom', Math.log2(zoom))
  api.picture('zoom', zoom)
  // A picture that fits in the window again goes back to its middle.
  if (zoom <= 1) movePicture(0, 0)
  showPicture()
}
function movePicture(across, down) {
  change('video-pan-x', across)
  change('video-pan-y', down)
  api.picture('move', `${across},${down}`)
}
function turn() {
  change('video-rotate', ((now['video-rotate'] || 0) + 90) % 360)
  api.picture('turn', now['video-rotate'])
  note(`${t('Turn')}: ${now['video-rotate']}°`)
  showPicture()
}
function resetPicture() {
  setShape('no')
  setZoom(1)
  change('video-rotate', 0)
  api.picture('turn', 0)
  for (const [name, what] of Object.entries(LOOKS)) {
    change(name, 0)
    api.picture(what, 0)
  }
  showPicture()
}
async function savePicture() {
  if (!playing()) return
  const name = await api.savePicture()
  note(name ? `${t('Saved')}: ${name}` : t('The picture could not be saved.'), 3000)
}
async function copyPicture() {
  if (!playing()) return
  note(t((await api.copyPicture()) ? 'Picture copied' : 'The picture could not be copied.'), 2000)
}

$('shotBtn').onclick = savePicture
$('copyBtn').onclick = copyPicture
$('shotsBtn').onclick = () => api.openPictures()
$('zoom').oninput = () => setZoom(Number($('zoom').value))
$('zoom').onchange = () => $('zoom').blur()
$('turnBtn').onclick = turn
$('pictureReset').onclick = resetPicture
for (const [name, what] of Object.entries(LOOKS)) {
  $(name).oninput = () => {
    change(name, Number($(name).value))
    api.picture(what, now[name])
  }
  $(name).onchange = () => $(name).blur()
}

// Dragging a zoomed picture moves it. It cannot be pushed out of the window.
let grip = null
// The small window has no title bar: dragging its picture moves the window.
let held = null
stage.addEventListener('mousedown', (e) => {
  if (small && e.button === 0 && zoomed() <= 1.01) held = { x: e.screenX, y: e.screenY }
})
addEventListener('mousemove', (e) => {
  if (!held || Math.hypot(e.screenX - held.x, e.screenY - held.y) < 5) return
  held = null
  api.dragWindow()
})
addEventListener('mouseup', () => { held = null })

stage.addEventListener('mousedown', async (e) => {
  if (e.button !== 0 || zoomed() <= 1.01 || !playing() || e.target.closest('button')) return
  const from = { x: e.clientX, y: e.clientY, across: now['video-pan-x'] || 0, down: now['video-pan-y'] || 0 }
  grip = from
  const size = await api.pictureSize()
  if (grip !== from || !size) return
  const r = stage.getBoundingClientRect()
  const fit = Math.min(r.width / size[0], r.height / size[1]) * zoomed()
  Object.assign(from, { wide: size[0] * fit, high: size[1] * fit, room: r })
})
addEventListener('mousemove', (e) => {
  if (!grip?.wide) return
  document.body.classList.add('moving')
  const within = (value, shown, all) => Math.min(Math.max(value, -Math.max(0, (all - shown) / 2 / all)), Math.max(0, (all - shown) / 2 / all))
  movePicture(
    within(grip.across + (e.clientX - grip.x) / grip.wide, grip.room.width, grip.wide),
    within(grip.down + (e.clientY - grip.y) / grip.high, grip.room.height, grip.high)
  )
})
addEventListener('mouseup', () => {
  grip = null
  document.body.classList.remove('moving')
})

function windowMenu(x, y) {
  openMenu([
    [t(full ? 'Leave full screen' : 'Full screen'), hint('full'), () => setFull(!full), small ? 'off' : ''],
    [t(small ? 'Leave the small window' : 'Small window on top'), hint('small'), () => setSmall(!small)],
    [t('Always on top'), hint('top'), () => setTop(!above), above ? 'chosen' : ''],
    [t('Window as big as the video'), hint('fit'), fitWindow, full || small || !playing() ? 'off' : '']
  ], x, y)
}

function pictureMenu(x, y) {
  const off = playing() ? '' : 'off'
  openMenu([
    [t('Save a picture'), hint('savePicture'), savePicture, off],
    [t('Copy a picture'), hint('copyPicture'), copyPicture, off],
    [t('Turn'), hint('turn'), turn, off],
    null,
    [t('More'), hint('picture'), () => (side.hidden || tab !== 'picture') && openTab('picture'), full ? 'off' : '']
  ], x, y)
}

// ---- History ----

const dayOf = (ms) => new Date(ms).toLocaleDateString(language === 'ar' ? 'ar-u-nu-latn' : 'en', { day: 'numeric', month: 'short' })
const pastOf = (el) => Number(el?.closest?.('#past li')?.dataset.i ?? -1)

function showPast() {
  const words = $('search').value.trim().toLowerCase()
  const found = past.map((item, i) => [item, i]).filter(([item]) => item.name.toLowerCase().includes(words))
  $('past').replaceChildren(...found.map(([item, i]) => {
    const li = document.createElement('li')
    li.dataset.i = i
    li.classList.toggle('picked', i === pickedPast)
    li.classList.toggle('gone', missing.has(i))
    const where = item.at > 0 ? `${clock(item.at)} / ${clock(item.length)}` : ''
    const sub = missing.has(i) ? t('File not found') : [where, dayOf(item.when)].filter(Boolean).join(' · ')
    li.append(
      Object.assign(document.createElement('span'), { className: 'name', textContent: item.name, title: item.name, dir: 'auto' }),
      Object.assign(document.createElement('span'), { className: 'sub', textContent: sub })
    )
    return li
  }))
  $('pastEmpty').textContent = t(past.length ? 'Nothing found.' : 'What you play will be listed here.')
  $('pastEmpty').hidden = found.length > 0
  // On the start page: one click goes on with the newest file, when it was stopped halfway.
  const last = past[0]
  $('continueBtn').hidden = !(last?.at > 0) || missing.has(0)
  $('continueBtn').textContent = last ? `${t('Continue')}: ${last.name} (${clock(last.at)})` : ''
}

// The list shows at once. Which files are gone comes a moment later, because a slow disk takes its time.
async function loadPast() {
  past = (await api.past()) ?? []
  if (pickedPast !== null && pickedPast >= past.length) pickedPast = null
  showPast()
  missing = new Set((await api.pastMissing()) ?? [])
  showPast()
}

$('search').oninput = showPast
$('continueBtn').onclick = () => api.playPast(0)
$('past').addEventListener('mousedown', (e) => {
  if (pastOf(e.target) < 0) return
  pickedPast = pastOf(e.target)
  for (const li of $('past').children) li.classList.toggle('picked', Number(li.dataset.i) === pickedPast)
})
$('past').addEventListener('dblclick', (e) => pastOf(e.target) >= 0 && api.playPast(pastOf(e.target)))
$('forgetBtn').onclick = () => past.length && $('sure').showModal()
$('sureBtn').onclick = () => {
  api.clearHistory()
  $('sure').close()
}
$('keepBtn').onclick = () => $('sure').close()

function pastMenu(index, x, y) {
  openMenu([
    [t('Play'), '', () => api.playPast(index), missing.has(index) ? 'off' : ''],
    [t('Remove from history'), hint('remove'), () => api.removePast(index)]
  ], x, y)
}

function move(index, by) {
  picked = index + by
  api.moveItem(index, index + by)
}
function rowMenu(index, x, y) {
  openMenu([
    [t('Play'), '', () => api.playItem(index)],
    [t('Remove'), hint('remove'), () => api.removeItem(index)],
    [t('Move up'), '', () => move(index, -1), index === 0 ? 'off' : ''],
    [t('Move down'), '', () => move(index, 1), index === list.names.length - 1 ? 'off' : '']
  ], x, y)
}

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
    [t('Open a file'), hint('open'), openFile],
    [t('Open a folder'), '', () => api.openFolder(false)],
    null,
    [t(stopped ? 'Play' : 'Pause'), hint('play'), togglePlay, off],
    [t('Next'), hint('next'), () => api.next(), off],
    [t('Previous'), hint('previous'), () => api.previous(), off],
    null,
    [t('Playing'), language === 'ar' ? '‹' : '›', () => playMenu(x, y)],
    [t('Subtitles'), language === 'ar' ? '‹' : '›', () => subsMenu(x, y)],
    [t('Sound'), language === 'ar' ? '‹' : '›', () => soundMenu(x, y)],
    [t('Picture'), language === 'ar' ? '‹' : '›', () => pictureMenu(x, y)],
    null,
    [t(now.mute ? 'Sound on' : 'Sound off'), hint('mute'), toggleMute],
    [t('Window'), language === 'ar' ? '‹' : '›', () => windowMenu(x, y)],
    [t('Playlist'), hint('list'), () => openTab('list'), full || small ? 'off' : ''],
    [t('History'), hint('past'), () => openTab('past'), full || small ? 'off' : ''],
    [t('File details'), hint('details'), showDetails, off],
    null,
    [t('Shortcuts'), hint('keys'), showKeys],
    [t('Settings'), '', () => $('settings').showModal()]
  ], x, y)
}

speedBtn.onclick = () => {
  const r = speedBtn.getBoundingClientRect()
  menu.hidden ? speedMenu(r.left, r.top) : closeMenu()
}
addEventListener('contextmenu', (e) => {
  e.preventDefault()
  if (e.target.closest('dialog')) return
  if (rowOf(e.target) >= 0) return rowMenu(rowOf(e.target), e.clientX, e.clientY)
  if (pastOf(e.target) >= 0) return pastMenu(pastOf(e.target), e.clientX, e.clientY)
  if (!e.target.closest('input')) mainMenu(e.clientX, e.clientY)
})
addEventListener('mousedown', (e) => {
  if (!e.target.closest('#menu, #speedBtn')) closeMenu()
})
addEventListener('blur', closeMenu)
// A click on a button of the bar leaves the keys with the player, not with that button.
for (const bar of [$('bar'), $('sideBar'), $('tabs'), $('pastBar'), $('subsPane'), $('soundPane'), $('picturePane')]) bar.addEventListener('mousedown', (e) => e.target.closest('button') && e.preventDefault())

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

function removePicked() {
  if (side.hidden) return
  if (tab === 'list' && picked !== null) api.removeItem(picked)
  if (tab === 'past' && pickedPast !== null) api.removePast(pickedPast)
}

// Everything a key can do: its name for the settings, what the list calls it, the keys it has until
// the user changes them, what it does, and whether holding the key down does it only once.
// Keys are known by their place on the keyboard, so they work while the keyboard is set to Arabic.
const ACTIONS = [
  ['play', 'Play or pause', ['Space'], togglePlay, true],
  ['back', 'Back 5 seconds', ['ArrowLeft'], () => hop(-5)],
  ['forward', 'Forward 5 seconds', ['ArrowRight'], () => hop(5)],
  ['farBack', 'Back 30 seconds', ['Ctrl+ArrowLeft'], () => hop(-30)],
  ['farForward', 'Forward 30 seconds', ['Ctrl+ArrowRight'], () => hop(30)],
  ['louder', 'Louder', ['ArrowUp'], () => setVolume(now.volume + 5)],
  ['quieter', 'Quieter', ['ArrowDown'], () => setVolume(now.volume - 5)],
  ['mute', 'Sound on or off', ['KeyM'], toggleMute, true],
  ['faster', 'Faster', ['Equal', 'NumpadAdd'], () => shift(1)],
  ['slower', 'Slower', ['Minus', 'NumpadSubtract'], () => shift(-1)],
  ['normalSpeed', 'Normal speed', ['Backspace'], () => setSpeed(1), true],
  ['stepForward', 'One picture forward', ['Period'], () => playing() && api.step(true)],
  ['stepBack', 'One picture back', ['Comma'], () => playing() && api.step(false)],
  ['jump', 'Jump to a time', ['Ctrl+KeyG'], askTime, true],
  ['next', 'Next file', ['PageDown', 'KeyN'], () => playing() && api.next(), true],
  ['previous', 'Previous file', ['PageUp', 'KeyP'], () => playing() && api.previous(), true],
  ['nextChapter', 'Next chapter', ['Ctrl+PageDown'], () => toChapter(1), true],
  ['previousChapter', 'Previous chapter', ['Ctrl+PageUp'], () => toChapter(-1), true],
  ['partStart', 'Repeat a part: start here', ['BracketLeft'], partStart, true],
  ['partEnd', 'Repeat a part: end here', ['BracketRight'], partEnd, true],
  ['partOff', 'Stop repeating the part', ['Backslash'], partOff, true],
  ['full', 'Full screen', ['KeyF'], () => setFull(!full), true],
  ['small', 'Small window on top', ['KeyW'], () => setSmall(!small), true],
  ['top', 'Always on top', ['KeyT'], () => setTop(!above), true],
  ['fit', 'Window as big as the video', ['Digit1', 'Numpad1'], fitWindow, true],
  ['open', 'Open a file', ['Ctrl+KeyO'], openFile, true],
  ['list', 'Playlist', ['KeyL'], () => openTab('list'), true],
  ['past', 'History', ['KeyH'], () => openTab('past'), true],
  ['subs', 'Subtitles', ['KeyS'], () => openTab('subs'), true],
  ['sound', 'Sound', ['KeyA'], () => openTab('sound'), true],
  ['picture', 'Picture', ['KeyI'], () => openTab('picture'), true],
  ['details', 'File details', ['KeyD'], showDetails, true],
  ['subsOnOff', 'Subtitles on or off', ['KeyV'], toggleSubs, true],
  ['subsEarlier', 'Subtitles earlier', ['KeyZ'], () => shiftSubs(-0.1)],
  ['subsLater', 'Subtitles later', ['KeyX'], () => shiftSubs(0.1)],
  ['soundEarlier', 'Sound earlier', ['KeyJ'], () => shiftSound(-0.1)],
  ['soundLater', 'Sound later', ['KeyK'], () => shiftSound(0.1)],
  ['savePicture', 'Save a picture of the video', ['Ctrl+KeyS'], savePicture, true],
  ['copyPicture', 'Copy a picture of the video', ['Ctrl+KeyC'], copyPicture, true],
  ['turn', 'Turn the picture', ['KeyR'], turn, true],
  ['remove', 'Remove from the playlist', ['Delete'], removePicked, true],
  ['keys', 'Shortcuts', ['F1'], showKeys, true]
].map(([id, text, keys, run, once]) => ({ id, text, keys, run, once }))

// What the mouse does. This cannot be changed.
const FIXED = [
  [['Mouse wheel'], 'Volume'],
  [['Ctrl', 'Mouse wheel'], 'Zoom'],
  [['Double-click'], 'Full screen'],
  [['Right-click'], 'Menu'],
  [['Esc'], 'Leave full screen, close a menu']
]

// The keys every action has now, and the action of every key.
const keysOf = Object.fromEntries(ACTIONS.map((action) => [action.id, [...action.keys]]))
let byKey = new Map()
function sortKeys() {
  byKey = new Map(ACTIONS.flatMap((action) => keysOf[action.id].map((key) => [key, action])))
}
sortKeys()

const SIGNS = { ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓', Equal: '+', Minus: '−', Period: '.', Comma: ',', BracketLeft: '[', BracketRight: ']', Backslash: '\\', Semicolon: ';', Quote: "'", Slash: '/', Backquote: '`', NumpadAdd: 'Num +', NumpadSubtract: 'Num −', NumpadMultiply: 'Num *', NumpadDivide: 'Num /', NumpadDecimal: 'Num .', NumpadEnter: 'Num Enter' }
// A key as it is written on the keyboard: "Ctrl+KeyG" becomes Ctrl and G.
function keyParts(key) {
  const parts = key.split('+')
  const place = parts.pop()
  const sign = place === 'Space' ? t('Space') : (SIGNS[place] ?? place.replace(/^Key|^Digit/, '').replace(/^Numpad/, 'Num '))
  return [...parts, sign]
}
// For the menus: the first key of an action.
const hint = (id) => (keysOf[id][0] ? keyParts(keysOf[id][0]).join('+') : '')
const pressed = (e) => `${e.ctrlKey ? 'Ctrl+' : ''}${e.shiftKey ? 'Shift+' : ''}${e.code}`

// The keys the user changed are kept, the others follow MMViewer.
function keepKeys() {
  const changed = ACTIONS.filter((action) => keysOf[action.id].join() !== action.keys.join()).map((action) => [action.id, keysOf[action.id]])
  api.setSetting('keys', changed.length ? JSON.stringify(Object.fromEntries(changed)) : '')
}
function readKeys(kept) {
  try {
    for (const [id, keys] of Object.entries(JSON.parse(kept || '{}'))) {
      if (id in keysOf && Array.isArray(keys)) keysOf[id] = keys.filter((key) => typeof key === 'string' && key.length < 40).slice(0, 2)
    }
  } catch { /* a broken entry leaves the keys as MMViewer has them */ }
  sortKeys()
}

// The key that is being changed in the list: { id, place }. While it is set, the next key is not used but kept.
let changing = null
let keyNews = ''
function takeKey(e) {
  e.preventDefault()
  e.stopPropagation()
  if (['ControlLeft', 'ControlRight', 'ShiftLeft', 'ShiftRight', 'AltLeft', 'AltRight', 'MetaLeft', 'MetaRight'].includes(e.code) || e.altKey || e.metaKey) return
  const key = pressed(e)
  keyNews = ''
  if (e.code !== 'Escape' && e.code !== 'Tab') {
    // A key does one thing. Whoever had it before loses it.
    const before = byKey.get(key)
    if (before && before.id !== changing.id) {
      keysOf[before.id] = keysOf[before.id].filter((one) => one !== key)
      keyNews = t('That key was taken from: {name}', { name: t(before.text) })
    }
    keysOf[changing.id][changing.place] = key
    keysOf[changing.id] = [...new Set(keysOf[changing.id])]
    sortKeys()
    keepKeys()
  }
  changing = null
  showKeys()
}

addEventListener('keydown', (e) => {
  if (changing) return takeKey(e)
  if (document.querySelector('dialog[open]') || e.altKey || e.metaKey) return
  // While the user types in the search box, the keys are letters.
  if (document.activeElement?.id === 'search') return e.code === 'Escape' && document.activeElement.blur()
  if (e.code === 'Escape') {
    if (!menu.hidden) return closeMenu()
    return small ? setSmall(false) : full && setFull(false)
  }
  // A button or slider reached with Tab keeps its own keys.
  const at = document.activeElement
  if (at?.tagName === 'BUTTON' && (e.code === 'Space' || e.code === 'Enter')) return
  if (at?.tagName === 'INPUT' && e.code.startsWith('Arrow')) return
  // With Shift held, a key without Shift in its name still counts: + is Shift and = on most keyboards.
  const action = byKey.get(pressed(e)) ?? (e.shiftKey ? byKey.get(`${e.ctrlKey ? 'Ctrl+' : ''}${e.code}`) : undefined)
  if (!action) return
  e.preventDefault()
  closeMenu()
  if (!(e.repeat && action.once)) action.run()
}, true)

stage.addEventListener('dblclick', (e) => {
  if (e.target.closest('button')) return
  small ? setSmall(false) : setFull(!full)
})

// One notch of the wheel is 100. A touchpad sends many small parts, which are added up.
let turned = 0
addEventListener('wheel', (e) => {
  if (e.target.closest('dialog, #menu, #side')) return
  turned += e.deltaY
  const notches = Math.trunc(turned / 100)
  if (!notches) return
  turned -= notches * 100
  // With Ctrl the wheel zooms the picture.
  if (e.ctrlKey) return setZoom(zoomed() * 1.1 ** -notches)
  setVolume(now.volume - notches * 5)
}, { passive: true })

// ---- List of shortcuts ----

const cap = (text) => Object.assign(document.createElement('kbd'), { textContent: text })

// In three parts side by side, so that the whole list is seen at once. A click on a key changes it.
function showKeys() {
  const line = (keys, text) => {
    const row = document.createElement('tr')
    const combo = Object.assign(document.createElement('span'), { className: 'combo' })
    combo.append(...keys)
    row.append(document.createElement('td'), Object.assign(document.createElement('td'), { textContent: t(text) }))
    row.firstChild.append(combo)
    return row
  }
  const lines = ACTIONS.map((action) => {
    const keys = keysOf[action.id].length ? keysOf[action.id] : ['']
    return line(keys.flatMap((key, place) => {
      const waiting = changing?.id === action.id && changing.place === place
      const button = Object.assign(document.createElement('button'), { className: 'key', title: t('Click a key to change it.') })
      button.classList.toggle('waiting', waiting)
      button.append(...(waiting ? ['…'] : key ? keyParts(key).map(cap) : [t('no key')]))
      button.onclick = () => {
        changing = waiting ? null : { id: action.id, place }
        keyNews = ''
        showKeys()
      }
      return place ? [` ${t('or')} `, button] : [button]
    }), action.text)
  })
  lines.push(...FIXED.map(([keys, text]) => line(keys.map((key) => cap(t(key))), text)))
  const third = Math.ceil(lines.length / 3)
  $('keyList').replaceChildren(...[lines.slice(0, third), lines.slice(third, third * 2), lines.slice(third * 2)].map((part) => {
    const table = document.createElement('table')
    table.append(...part)
    return table
  }))
  $('keyHint').textContent = changing ? t('Press the new key. Esc cancels.') : keyNews || t('Click a key to change it.')
  if (!$('keys').open) $('keys').showModal()
}
$('keysClose').onclick = () => $('keys').close()
$('keys').addEventListener('close', () => { changing = null })
$('keysReset').onclick = () => {
  for (const action of ACTIONS) keysOf[action.id] = [...action.keys]
  changing = null
  keyNews = ''
  sortKeys()
  keepKeys()
  showKeys()
}

// ---- New versions ----

// The newest version, when it is newer than this one. Nothing when it is not, or when it is not known.
let newer = null
function showNews() {
  for (const id of ['news', 'newsInSettings']) {
    $(id).hidden = !newer
    $(id).querySelector('span').textContent = newer ? t('MMViewer {version} is available.', { version: newer }) : ''
  }
}
function isNewer(a, b) {
  const [x, y] = [a, b].map((v) => v.split('.').map(Number))
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] > y[i]
  return false
}
// Says nothing when it does not work: being offline is no reason to bother anyone.
async function checkVersion(current) {
  try {
    const r = await fetch('https://api.github.com/repos/AkhBusiness/MMViewer/releases/latest', { cache: 'no-store' })
    const latest = r.ok && /^v?(\d+\.\d+\.\d+)$/.exec((await r.json()).tag_name)?.[1]
    if (latest && isNewer(latest, current)) newer = latest
  } catch { return }
  showNews()
}
for (const button of document.querySelectorAll('.getBtn')) button.onclick = () => api.openRelease()
$('laterBtn').onclick = () => {
  newer = null
  showNews()
}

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
  showPast()
  showSubs()
  showSound()
  showPicture()
  showTab()
  showNews()
  show()
}

$('settingsBtn').onclick = () => $('settings').showModal()
$('typesBtn').onclick = () => api.defaultApps()
$('keysBtn').onclick = () => {
  $('settings').close()
  showKeys()
}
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
  if (/^#[0-9a-f]{6}$/i.test(kept.sub_color ?? '')) subColor = kept.sub_color.toUpperCase()
  if (LETTERS.some(([, value]) => value === kept.sub_letters)) subLetters = kept.sub_letters
  even = kept.even === 'on'
  readKeys(kept.keys)
  if (kept.version) checkVersion(kept.version)
  if (kept.sub_font) subText.font = kept.sub_font
  subText.bold = kept.sub_bold === 'on'
  subText.italic = kept.sub_italic === 'on'
  subText.box = kept.sub_box === 'on'
  if (Number(kept.sub_outline) >= 0) subText.outline = Number(kept.sub_outline)
  api.fontNames().then((names) => {
    fonts = names ?? []
    showSubs()
  })
  above = kept.top === 'on'
  if (kept.list && kept.list !== 'closed') {
    tab = kept.list in TABS ? kept.list : 'list'
    setList(true, false)
  }
  loadPast()
  await api.onChange(changed)
  api.ready()
}
begin()
