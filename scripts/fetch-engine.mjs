// Downloads the playback engine (libmpv, LGPL build) into vendor/, and checks it against a known SHA-256.
// One fixed build, so every setup has the same engine. To move to a newer one, change the three lines below.
import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const TAG = '2026-12-31-26d96d4092'
const FILE = 'mpv-dev-lgpl-x86_64-20261231-git-26d96d4092.7z'
const SHA256 = '701a6a094c39c90fb9d85b6a5c01bf43f2f0b01529b8c5fc6e27ea8ceeaffbe7'

const out = resolve('vendor')
const dll = join(out, 'libmpv-2.dll')
if (!existsSync(dll)) {
  mkdirSync(out, { recursive: true })
  console.log(`Downloading ${FILE}...`)
  const res = await fetch(`https://github.com/zhongfly/mpv-winbuild/releases/download/${TAG}/${FILE}`)
  if (!res.ok) throw new Error(`${res.status} for ${FILE}`)
  const data = Buffer.from(await res.arrayBuffer())
  if (createHash('sha256').update(data).digest('hex') !== SHA256) throw new Error(`Checksum mismatch: ${FILE}`)
  const tmp = join(out, 'tmp')
  mkdirSync(tmp, { recursive: true })
  writeFileSync(join(tmp, 'a.7z'), data)
  // Windows' own tar can read 7z files.
  execFileSync(join(process.env.SystemRoot, 'System32', 'tar.exe'), ['-xf', 'a.7z'], { cwd: tmp })
  copyFileSync(join(tmp, 'libmpv-2.dll'), dll)
  // The headers are kept beside it for whoever builds the app; they are not put in the setup.
  mkdirSync(join(out, 'include'), { recursive: true })
  for (const h of ['client.h']) copyFileSync(join(tmp, 'include', 'mpv', h), join(out, 'include', h))
  rmSync(tmp, { recursive: true, force: true })
}
console.log('Ready:', dll)
