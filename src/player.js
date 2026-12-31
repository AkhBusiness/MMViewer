const $ = (id) => document.getElementById(id)
const stage = $('stage'), start = $('start'), message = $('message')
const seek = $('seek'), time = $('time'), volume = $('volume')
const playBtn = $('playBtn'), muteBtn = $('muteBtn'), fullBtn = $('fullBtn')

const ICONS = {
  play: 'M8 5.5v13a1 1 0 0 0 1.5.9l10.5-6.5a1 1 0 0 0 0-1.8L9.5 4.6A1 1 0 0 0 8 5.5Z',
  pause: 'M7 5h3.5v14H7zM13.5 5H17v14h-3.5z',
  sound: 'M4 9.5h3.5L12 5.5v13l-4.5-4H4zM15.5 9a4.2 4.2 0 0 1 0 6M18 6.5a7.8 7.8 0 0 1 0 11',
  muted: 'M4 9.5h3.5L12 5.5v13l-4.5-4H4zM16 9.5l5 5M21 9.5l-5 5',
  full: 'M4 9V4.5h4.5M15.5 4.5H20V9M20 15v4.5h-4.5M8.5 19.5H4V15',
  small: 'M8.5 4.5V9H4M20 9h-4.5V4.5M15.5 19.5V15H20M4 15h4.5v4.5'
}

// What the app last said. Nothing here is guessed by the page.
const now = { file: null, 'time-pos': 0, duration: 0, pause: false, mute: false, volume: 100, 'eof-reached': false }
let dragging = false
let full = false

function clock(seconds) {
  const s = Math.max(0, Math.floor(seconds || 0))
  const two = (n) => String(n).padStart(2, '0')
  const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60
  return h ? `${h}:${two(m)}:${two(s % 60)}` : `${m}:${two(s % 60)}`
}

function button(el, icon, name) {
  el.querySelector('path').setAttribute('d', ICONS[icon])
  el.title = name
  el.setAttribute('aria-label', name)
}

function show() {
  const playing = now.file !== null
  start.hidden = playing
  playBtn.disabled = seek.disabled = !playing
  const stopped = !playing || now.pause || now['eof-reached']
  button(playBtn, stopped ? 'play' : 'pause', stopped ? 'Play' : 'Pause')
  const silent = now.mute || now.volume === 0
  button(muteBtn, silent ? 'muted' : 'sound', now.mute ? 'Sound on' : 'Sound off')
  button(fullBtn, full ? 'small' : 'full', full ? 'Leave full screen' : 'Full screen')
  seek.max = now.duration || 0
  if (!dragging) seek.value = now['time-pos'] || 0
  time.textContent = `${clock(dragging ? Number(seek.value) : now['time-pos'])} / ${clock(now.duration)}`
  if (document.activeElement !== volume) volume.value = now.volume
}

api.onChange((name, value) => {
  if (name === 'file') {
    message.hidden = true
  } else if (name === 'failed' || name === 'broken') {
    now.file = null
    message.textContent = name === 'failed' ? 'This file could not be played.' : 'A part of MMViewer is missing. Install it again.'
    message.hidden = false
    $('startBtn').hidden = name === 'broken'
    $('openBtn').disabled = name === 'broken'
    return show()
  }
  now[name] = value
  show()
}).then(api.ready)

$('openBtn').onclick = $('startBtn').onclick = () => api.open()
playBtn.onclick = () => api.togglePlay()
muteBtn.onclick = () => api.toggleMute()
volume.oninput = () => api.volume(Number(volume.value))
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

function setFull(on) {
  full = on
  document.body.classList.toggle('full', on)
  api.fullscreen(on)
  wake()
  show()
}
fullBtn.onclick = () => setFull(!full)
addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && full) setFull(false)
})

// In full screen the bar and the mouse pointer go away after a moment without moving.
let sleep
function wake() {
  document.body.classList.remove('idle')
  clearTimeout(sleep)
  if (full) sleep = setTimeout(() => !$('bar').matches(':hover') && document.body.classList.add('idle'), 2500)
}
addEventListener('mousemove', wake)

// Tells the app where the video goes.
function place() {
  const r = stage.getBoundingClientRect(), k = devicePixelRatio
  api.stage(Math.round(r.left * k), Math.round(r.top * k), Math.round(r.width * k), Math.round(r.height * k))
}
new ResizeObserver(place).observe(stage)
addEventListener('resize', place)

addEventListener('contextmenu', (e) => e.preventDefault())
show()
