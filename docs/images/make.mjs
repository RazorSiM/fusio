// SPDX-License-Identifier: Apache-2.0
// Copyright 2026 Fusio Contributors
//
// Makes the pictures of the documentation with Fusio itself:
//
//     cargo build --release
//     node docs/images/make.mjs              # all of them
//     node docs/images/make.mjs rows steps   # only these
//     node docs/images/make.mjs --final colourways   # renders in full size
//
// It needs ImageMagick, and Blender for the renders. What the pictures show is in `source/`, in
// `examples/demo` and in the documents: their snippets are drawn as they are written there.
// Projects are kept in `.work/`, so a second run only renders what has changed.

import { execFileSync } from 'node:child_process'
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const images = dirname(fileURLToPath(import.meta.url))
const docs = dirname(images)
const root = dirname(docs)
const work = join(images, '.work')
const font = join(root, 'assets/fonts/FusioSans/FusioSans-Bold.otf')
const fusioPath = resolve(process.env.FUSIO ?? join(root, 'target/release/fusio'))

const options = process.argv.slice(2)
const final = options.includes('--final')
const chosen = options.filter((option) => !option.startsWith('--'))

const INK = '#2A2430'
const PUTTY = '#9C9088'
const PLASTER = '#E3DED2'
const DAMSON = '#5B4C5C'

const run = (program, args, cwd = work) =>
  execFileSync(program, args, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 1 << 28 })
const fusio = (...args) => run(fusioPath, args)
const magick = (...args) => run('magick', args.map(String))
const json = (file) => JSON.parse(readFileSync(file, 'utf8'))
const save = (file, value) => {
  mkdirSync(dirname(file), { recursive: true })
  writeFileSync(file, typeof value === 'string' ? value : JSON.stringify(value, null, 2))
}

/**
 * Write a picture into this folder, not wider than `width`. Previews are lossless: compression makes
 * bands of their smooth shading. Renders are not, they would be ten times the size.
 */
function publish(from, name, { width = 1600, crop, extra = [], render = false } = {}) {
  const cut = crop ? ['-crop', crop, '+repage'] : []
  const webp = ['-define', 'webp:method=6']
  if (render) webp.push('-quality', 95, '-define', 'webp:use-sharp-yuv=true')
  else webp.push('-define', 'webp:lossless=true')
  magick(from, ...cut, ...extra, '-resize', `${width}x>`, ...webp, join(images, `${name}.webp`))
  console.log(`  ${name}.webp`)
}

/** A copy of a project to work on. Its build and renders stay there from one run to the next. */
function project(from, name) {
  const folder = join(work, name)
  mkdirSync(folder, { recursive: true })
  const mine = (file) => !/\/(build|renders|previews)(\/|$)/.test(file.slice(from.length))
  cpSync(from, folder, { recursive: true, filter: mine })
  return folder
}

const source = (name) => project(join(images, 'source', name), name)

/** The previews of a project, in its own colours: the snippets of format.md have colourways too. */
function preview(folder, ...args) {
  const out = join(folder, 'previews')
  rmSync(out, { recursive: true, force: true })
  fusio('preview', folder, '-o', out, '--colourway', 'default', ...args)
  return (picture) => join(out, 'default', `${picture}.png`)
}

/** Where places in units are in the preview of a kit whose keys start at (0, 0). */
function places(folder, kit) {
  const args = ['--kit', kit, '--colourway', 'default', '--json']
  const [picture] = JSON.parse(fusio('preview', folder, '-o', join(folder, 'previews'), ...args)).previews
  const [width, height] = picture.size_px
  const unit = (width / picture.size_mm[0]) * 19.05
  const margin = (json(join(folder, 'keyset.json')).margin ?? 0.5) * unit
  return { file: picture.png, width, height, at: (units) => Math.round(margin + units * unit) }
}

/** Render the pictures of a project, and say where one is. */
function render(folder, ...args) {
  const preset = final ? 'final' : 'preview'
  fusio('blender', 'render', folder, '--preset', preset, ...args)
  const { slug } = json(join(folder, 'build/manifest.json'))
  return (picture) => join(folder, 'renders', `${slug}_${picture}_${preset}.png`)
}

/**
 * Render the keyboards of a project with some of its caps turned over, or all of them, and say where
 * one is. No picture of Fusio's own shows a cap from below, so this goes on from its .blend file.
 */
function renderTurned(folder, caps = []) {
  fusio('blender', 'build', folder, '--underside')
  const { slug } = json(join(folder, 'build/manifest.json'))
  const turned = join(folder, 'build/turned.blend')
  const renders = join(folder, 'renders')
  const preset = final ? 'final' : 'preview'
  const blender = (script, ...args) =>
    run('blender', ['-b', '--factory-startup', '--python-exit-code', '1', '-P', script, '--', ...args])
  blender(join(images, 'turn.py'), join(folder, 'build', `${slug}.blend`), turned, ...caps)
  const placements = Object.keys(json(join(folder, 'keyset.json')).placements)
  const chosen = placements.flatMap((name) => ['--placement', name])
  blender(join(root, 'backends/blender/fusio_cycles.py'), 'render', turned, '-o', renders, '--preset', preset, ...chosen)
  return (picture) => join(renders, `${slug}_${picture}_${preset}.png`)
}

/** Lines and words over a picture. */
function draw(from, to, { lines = [], words = [], colour = INK, width = 3 }) {
  const args = [from, '-fill', 'none', '-stroke', colour, '-strokewidth', width]
  for (const [x1, y1, x2, y2] of lines) args.push('-draw', `line ${x1},${y1} ${x2},${y2}`)
  args.push('-stroke', 'none', '-font', font)
  for (const { text, x, y, size = 40, align = 'middle', fill = colour } of words) {
    const quoted = text.replace(/['\\]/g, '\\$&')
    args.push('-fill', fill, '-pointsize', size)
    args.push('-draw', `text-anchor ${align} text ${x},${y} '${quoted}'`)
  }
  magick(...args, to)
}

/** Rows of a profile from their left, true to scale. */
function outlines(profile, names, name) {
  const px = 24 // to the millimetre
  const gap = 21 * px
  const floor = (profile === 'sa' ? 20 : 17) * px
  const args = ['-size', `${names.length * gap + 2 * px}x${floor + 5 * px}`, `xc:${PUTTY}`]
  const words = []
  names.forEach((row, index) => {
    const file = join(work, `${profile}-${row}.obj`)
    // Walls that bulge need the finer mesh to look round.
    fusio('cap', 'mesh', `${profile} ${row} 1u`, '-o', file, '--detail', profile === 'sa' ? '2' : '1')
    const points = readFileSync(file, 'utf8')
      .split('\n')
      .filter((line) => line.startsWith('v '))
      .map((line) => line.split(' ').slice(2).map(Number))
    const middle = (index + 0.5) * gap + px
    // The typist is at the right.
    const outline = hull(points.map(([y, z]) => [middle - y * px, floor - z * px]))
    const height = Math.max(...points.map(([, z]) => z))
    args.push('-fill', PLASTER, '-stroke', INK, '-strokewidth', 3)
    args.push('-draw', `polygon ${outline.map((p) => p.map((v) => v.toFixed(1)).join(',')).join(' ')}`)
    words.push({ text: row, x: middle, y: floor - 2.4 * px, size: 64 })
    words.push({ text: `${height.toFixed(2)} mm`, x: middle, y: floor + 3 * px, size: 40 })
  })
  const page = join(work, `${name}.png`)
  magick(...args, page)
  draw(page, page, { lines: [[px, floor + 2, names.length * gap + px, floor + 2]], words })
  publish(page, name)
}

/** The blocks of code in a document, with what stands behind their fences. */
function blocks(document) {
  const text = readFileSync(join(docs, document), 'utf8')
  return [...text.matchAll(/^\s*```(\S[^\n]*)\n([^]*?)^\s*```$/gm)].map(([, info, body]) => ({ info, body }))
}

/** Add the fields of an object and the entries of a list to those that are there. */
function add(to, more) {
  for (const [name, value] of Object.entries(more)) {
    if (Array.isArray(value) && Array.isArray(to[name])) to[name].push(...value)
    else if (value && typeof value === 'object' && to[name]) add(to[name], value)
    else to[name] = value
  }
}

/** The project that the snippets of these documents make up. */
function snippets(name, ...documents) {
  const folder = join(work, name)
  rmSync(folder, { recursive: true, force: true })
  const files = {}
  for (const { info, body } of documents.flatMap(blocks)) {
    const [, language, path] = info.match(/^(\S+) (\S+)$/) ?? []
    if (language === 'json') add((files[path] ??= {}), JSON.parse(body))
    else if (path) files[path] = body
  }
  for (const [path, value] of Object.entries(files)) save(join(folder, path), value)
  return folder
}

// ------------------------------------------------------------------------------------- the pictures

const pictures = {
  /** The tutorial: a picture after each of its previews. */
  steps() {
    const folder = join(work, 'tutorial')
    rmSync(folder, { recursive: true, force: true })
    mkdirSync(folder, { recursive: true })
    const shown = ['kit_base', 'kit_base', 'kit_base', 'kits', 'layout_desk']
    let step = 0
    for (const { info, body } of blocks('getting-started.md')) {
      if (info.startsWith('json ')) {
        const file = join(folder, info.slice(5))
        const value = json(file)
        add(value, JSON.parse(body))
        save(file, value)
      } else if (info === 'sh') {
        for (const line of body.split('\n').filter((line) => line.startsWith('fusio '))) {
          const words = line.split(' ').slice(1)
          if (['blender', 'sheet', 'web'].includes(words[0])) continue
          run(fusioPath, words, folder)
          if (words[0] !== 'preview') continue
          publish(join(folder, 'my-keyset/previews', `${shown[step]}.png`), `step-${++step}`, { width: 1400 })
        }
      }
    }
    if (step !== shown.length) throw new Error(`the tutorial has ${step} previews`)
  },

  /** The example of format.md, with its places in units. */
  places() {
    const folder = snippets('harbour', 'format.md')
    const { file, width, height, at } = places(folder, 'base')
    const { backdrop } = json(join(folder, 'keyset.json'))
    const [left, bottom, size, wide] = [90, 80, 34, 2 * width]
    const page = join(work, 'places.png')
    magick('-size', `${wide + left}x${height + bottom}`, `xc:${PLASTER}`, page)
    magick(page, '-fill', backdrop, '-draw', `rectangle ${left},0 ${wide + left},${height - 1}`, page)
    magick(page, file, '-geometry', `+${left}+0`, '-composite', page)
    const lines = []
    const words = []
    for (let n = 0; at(n) < wide; n++) {
      lines.push([left + at(n), height, left + at(n), height + 14])
      words.push({ text: `${n}`, x: left + at(n), y: height + 54, size })
    }
    for (let n = 0; at(n) < height; n++) {
      lines.push([left - 14, at(n), left, at(n)])
      words.push({ text: `${n}`, x: left - 40, y: at(n) + 12, size })
    }
    words.push({ text: 'x', x: left + at(0.5), y: height + 54, size, fill: DAMSON })
    words.push({ text: 'y', x: left - 40, y: at(0.5) + 12, size, fill: DAMSON })
    draw(page, page, { lines, words })
    publish(page, 'places', { width: 1400 })
  },

  forms: () => publish(preview(source('forms'))('kit_forms'), 'forms'),
  /** The kit of surface.md that mixes words and icons. */
  mixed: () => publish(preview(snippets('mixed', 'format.md', 'surface.md'), '--kit', 'mods')('kit_mods'), 'mixed'),
  scripts: () => publish(preview(source('scripts'))('kits'), 'scripts'),
  /** Standard legends on SA caps, without a script and with some. */
  sa: () => publish(preview(source('sa'))('kits'), 'sa'),

  /** The legends and artwork that the snippets of surface.md add. */
  own() {
    const { file, at } = places(snippets('surface', 'format.md', 'surface.md'), 'base')
    const [left, top, right, bottom] = [7.6, -0.4, 12.4, 2.4].map(at)
    publish(file, 'own-legends', { crop: `${right - left}x${bottom - top}+${left}+${top}`, width: 1000 })
  },

  /** The template of a novelty, as `fusio cap template` writes it. */
  template() {
    const file = join(images, 'template.svg')
    rmSync(file, { force: true })
    fusio('cap', 'template', 'cherry R1 1u', '-o', file)
    console.log('  template.svg')
  },

  /** The rows of the profiles from their left, true to scale. */
  rows() {
    outlines('cherry', ['R0', 'R1', 'R2', 'R3', 'R4', 'R5'], 'rows')
    outlines('sa', ['R1', 'R2', 'R3', 'R4'], 'rows-sa')
  },

  /** A layout file of layouts.md with its placement. */
  pad() {
    const folder = snippets('pad', 'format.md', 'layouts.md')
    const { backdrop } = json(join(folder, 'keyset.json'))
    const wide = ['-gravity', 'center', '-background', backdrop, '-extent', '210%x100%']
    publish(preview(folder)('layout_pad'), 'pad', { extra: wide })
  },

  /** A keyboard that a kit only covers in part. */
  coverage() {
    const folder = project(join(root, 'examples/demo'), 'coverage')
    const file = join(folder, 'keyset.json')
    const keyset = json(file)
    keyset.kits = [{ kit: 'base', at: [0, 0] }]
    delete keyset.placements
    delete keyset.cameras
    save(file, keyset)
    publish(preview(folder, '--layout', 'example:hhkb-7u')('layout_hhkb-7u'), 'coverage')
  },

  /** The example boards in the colours of the demo, with the starter kits that layouts.md names. */
  boards() {
    const table = readFileSync(join(docs, 'layouts.md'), 'utf8')
    const rows = [...table.matchAll(/^\| `([^`]+)` \| \d+ \| ([^|]+) \| !\[/gm)]
    const boards = rows.map(([, name, kits]) => ({ name, kits: [...kits.matchAll(/`([^`]+)`/g)].map(([, kit]) => kit) }))
    const folder = project(join(root, 'examples/demo'), 'boards')
    rmSync(join(folder, 'kits'), { recursive: true })
    const kits = [...new Set(boards.flatMap(({ kits }) => kits))]
    for (const kit of kits) fusio('kit', 'scaffold', kit, '-o', join(folder, 'kits', `${kit}.json`))
    const file = join(folder, 'keyset.json')
    const keyset = json(file)
    delete keyset.cameras
    let y = 0
    keyset.kits = kits.map((kit) => {
      const kitJson = json(join(folder, `kits/${kit}.json`))
      const height = kitJson.keys.reduce((max, key) => Math.max(max, key.y + (key.h ?? 1)), 0)
      const entry = { kit, at: [0, y] }
      y = Math.ceil((y + height + 1) * 4) / 4
      return entry
    })
    keyset.placements = Object.fromEntries(boards.map(({ name, kits }) => [name, { layout: `example:${name}`, kits }]))
    save(file, keyset)
    const picture = preview(folder)
    for (const { name } of boards) publish(picture(`layout_${name}`), `board-${name}`, { width: 900 })
  },

  /** Part of a legend atlas. */
  atlas() {
    const folder = project(join(root, 'examples/demo'), 'atlas')
    fusio('export', folder, '-o', join(folder, 'build'), '--target', 'kits')
    publish(join(folder, 'build/legends.png'), 'atlas', { crop: '1800x760+0+0', width: 1200 })
  },

  preview() {
    const folder = project(join(root, 'examples/demo'), 'demo')
    publish(preview(folder)('layout_hhkb'), 'preview-keyboard')
  },

  // ---------------------------------------------------------------------------- made with Blender

  keyboard() {
    const folder = project(join(root, 'examples/demo'), 'demo')
    const picture = render(folder, '--camera', 'Overview')
    render(folder, '--placement', 'hhkb')
    publish(picture('layout_hhkb'), 'keyboard', { width: 1920, render: true })
    fusio('sheet', folder, '--camera', 'Overview')
    publish(picture('Overview_kit').replace('_kit_final', '_kit'), 'kit-sheet', { render: true })
  },

  /** A keyboard from each of the places where its camera can stand. */
  cameras() {
    const folder = project(join(root, 'examples/demo'), 'cameras')
    const names = JSON.parse(fusio('list', 'cameras', '--json')).items.map(({ name }) => name)
    const file = join(folder, 'keyset.json')
    const keyset = json(file)
    const { hhkb } = keyset.placements
    delete keyset.cameras
    keyset.kits = keyset.kits.filter(({ kit }) => hhkb.kits.includes(kit))
    keyset.placements = Object.fromEntries(names.map((camera) => [camera, { ...hhkb, camera }]))
    save(file, keyset)
    const picture = render(folder, ...names.flatMap((name) => ['--placement', name]))
    const [width, height, gap] = [1000, 562, 8]
    const page = join(work, 'cameras.png')
    const files = names.map((name) => picture(`layout_${name}`))
    magick('montage', ...files, '-tile', '2x', '-geometry', `${width}x${height}+${gap}+${gap}`, '-background', PLASTER, page)
    const words = names.map((name, n) => ({
      text: name,
      x: (n % 2) * (width + 2 * gap) + gap + 32,
      y: Math.floor(n / 2) * (height + 2 * gap) + gap + 56,
      align: 'start'
    }))
    draw(page, page, { words })
    publish(page, 'cameras', { render: true })
  },

  shapes() {
    const picture = render(source('shapes'), '--placement', 'caps')('layout_caps')
    publish(picture, 'shapes', { extra: ['-gravity', 'center', '-crop', '100%x66%+0+0', '+repage'], render: true })
  },

  plastics() {
    const picture = render(source('plastics'), '--placement', 'caps')('layout_caps')
    publish(picture, 'plastics', { extra: ['-gravity', 'center', '-crop', '100%x66%+0+0', '+repage'], render: true })
  },

  undersides() {
    publish(renderTurned(source('undersides'))('layout_caps'), 'undersides', { render: true })
  },

  /** The same caps from above and, in the row before them, from below. */
  inside() {
    const folder = source('inside')
    const below = json(join(folder, 'layouts/caps.json')).seats.filter(({ y }) => y > 0)
    // The second cap with a legend has a number behind its name.
    const names = below.map(({ accepted_legends: [legend] }) => `caps.${legend}.2`)
    const picture = renderTurned(folder, names)('layout_caps')
    publish(picture, 'inside', { extra: ['-gravity', 'center', '-crop', '100%x80%+0+20', '+repage'], render: true })
  },

  /** Single caps from above. */
  close() {
    const folder = source('close')
    const picture = render(folder)
    const { cameras, caps } = json(join(folder, 'build/manifest.json')).kit_sheet
    for (const { name, kits, lo_mm, hi_mm, size_px } of cameras) {
      const px = size_px[0] / (hi_mm[0] - lo_mm[0]) / (final ? 1 : 2)
      const { matrix } = caps.find(({ kit }) => kits.includes(kit))
      const [width, height] = [58 * px, 24 * px].map(Math.round)
      const left = Math.round((matrix[0][3] - lo_mm[0]) * px - width / 2)
      const top = Math.round((hi_mm[1] - matrix[1][3]) * px - height / 2)
      publish(picture(name), name, { crop: `${width}x${height}+${left}+${top}`, render: true })
    }
  },

  /** The keyboard of the home page in several palettes. */
  colourways() {
    for (const { name, ...colours } of json(join(images, 'source/colourways.json'))) {
      const slug = name.toLowerCase().replaceAll(' ', '-')
      const folder = project(join(root, 'examples/demo'), slug)
      const file = join(folder, 'keyset.json')
      const { kits, placements, schema_version } = json(file)
      const used = kits.filter(({ kit }) => placements.hhkb.kits.includes(kit))
      save(file, { schema_version, name, ...colours, kits: used, placements })
      // The artwork on Esc takes the colours of the palette.
      const { palette, styles } = colours
      const pour = readFileSync(join(root, 'assets/novelties/pour.svg'), 'utf8')
        .replace('stroke="#E67E3C"', `stroke="${palette[styles.accent.cap]}"`)
        .replace('fill="#F6E3C0"', `fill="${palette[styles.pour.legend]}"`)
      save(join(folder, 'novelties/pour.svg'), pour)
      const kit = join(folder, 'kits/extras.json')
      save(kit, readFileSync(kit, 'utf8').replace('"fusio/pour"', '"pour"').replace('"copper"', '"accent"'))
      const picture = render(folder, '--placement', 'hhkb')('layout_hhkb')
      publish(picture, `home-${slug}`, { width: 2560, render: true })
    }
  }
}

/** The convex hull of points, by Andrew's monotone chain. */
function hull(points) {
  points.sort(([ax, ay], [bx, by]) => ax - bx || ay - by)
  const half = (list) => {
    const chain = []
    for (const p of list) {
      const turns = ([ax, ay], [bx, by]) => (bx - ax) * (p[1] - ay) - (by - ay) * (p[0] - ax)
      while (chain.length > 1 && turns(chain.at(-2), chain.at(-1)) <= 0) chain.pop()
      chain.push(p)
    }
    return chain.slice(0, -1)
  }
  return [...half(points), ...half(points.reverse())]
}

const unknown = chosen.filter((name) => !(name in pictures))
if (unknown.length) {
  console.error(`there is no picture '${unknown[0]}' (there are: ${Object.keys(pictures).join(', ')})`)
  process.exit(2)
}
if (!existsSync(fusioPath)) {
  console.error(`there is no ${fusioPath}: run \`cargo build --release\``)
  process.exit(1)
}
mkdirSync(work, { recursive: true })
for (const [name, make] of Object.entries(pictures)) {
  if (chosen.length && !chosen.includes(name)) continue
  console.log(name)
  make()
}
