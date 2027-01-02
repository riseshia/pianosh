import { engraver, sheets } from './engrave.js'
import { isKnown, t, told } from './text.js'

const { invoke } = window.__TAURI__.core
const where = new URLSearchParams(location.search), open = { id: where.get('id'), version: where.get('version') }
const $ = id => document.getElementById(id)
const player = $('player')
let state, song, proposing = false
/** Settles when the change that is being made is done. */
let busy = null
/** The bar last clicked, or null for the whole song. */
let picked = null
/** Whether its section was clicked and not the bar itself. */
let asSection = false
/** The stage or proposal that is shown in place of the current one until it is applied or left. */
let trial = null, showNew = true
/** Leaves other sections with the same phrase as they are. */
let alone = false
/** The stages before the last change. Notes that differ from them stay marked until something else is chosen. */
let before = null

const call = (command, args = {}) => invoke(command, { open, ...args })
const element = (tag, props = {}, ...children) => { const e = Object.assign(document.createElement(tag), props); e.append(...children); return e }
function toast(text, undoable = false) {
  $('toast').firstElementChild.textContent = text
  $('toast').lastElementChild.hidden = !undoable
  $('toast').classList.add('show')
  clearTimeout(toast.t)
  toast.t = setTimeout(hush, 6000)
}
const hush = () => $('toast').classList.remove('show')
const fail = e => toast(t('error.problem', { detail: told(e) }))

// Names
const sectionAt = bar => state.sections.findIndex(s => s.first <= bar && bar < s.end)
/** As in the score. An upbeat at the start is not counted and has the number 0. */
const numberOf = bar => bar + state.firstNumber
const rangeOf = s => ({ first: Math.max(numberOf(s.first), 1), end: Math.max(numberOf(s.end - 1), 1) })
const barsOf = s => t('editor.bars', rangeOf(s))
const letterOf = section => state.sections[section].letter
const ABOUT = {
  0: 'about.original', 8: 'about.easier', 10: 'about.easy',
  5: 'about.held', 6: 'about.oompah', 7: 'about.broken',
}
const styleName = (stage, section) => {
  if (stage < state.stages.length) return t(state.stages[stage])
  // Saved proposals may name variations that there are no more.
  return state.sections[section].proposals[stage - state.stages.length].name.filter(isKnown).map(key => t(key)).join(t('list.separator'))
}

// What is chosen
const chosen = () => picked == null ? null : sectionAt(picked)
/** The sections that a choice is about. */
function concerned() {
  const section = chosen()
  if (section == null) return state.sections.map((_, i) => i)
  return alone ? [section] : [section, ...state.sections[section].same].sort((a, b) => a - b)
}
const levels = () => state.sections.map(s => s.stage)
function currentStage() {
  const stages = chosen() == null ? new Set(levels()) : new Set([state.sections[chosen()].stage])
  return stages.size === 1 ? [...stages][0] : null
}
const tried = () => trial == null ? null : { section: chosen(), stage: trial, everywhere: !alone }
const preview = () => showNew ? tried() : null
function against() {
  if (trial != null) return { levels: null, preview: showNew ? null : tried() }
  return before && { levels: before, preview: null }
}
function target() {
  const section = chosen(), places = concerned().length
  if (section == null) return t('editor.whole')
  const name = letterOf(section)
  return places > 1 ? t('editor.places', { name, n: places }) : name
}

// The score
const staves = node => [...node.querySelectorAll('g.staff')].flatMap(s => [...s.children].filter(c => c.tagName === 'path').map(c => c.getBoundingClientRect()))
/** Puts drawn pages into their boxes, and finds out where on them each beat is. Places are shares of a box, so that they hold at any size. */
function show(boxes, { pages, onsets }) {
  boxes.forEach((box, i) => { box.innerHTML = pages[i] })
  const places = new Map(), notes = new Map(), lines = []
  for (const box of boxes) {
    const page = box.getBoundingClientRect(), x = v => (v - page.left) / page.width, y = v => (v - page.top) / page.height
    for (const system of box.querySelectorAll('g.system')) {
      const drawn = staves(system)
      if (!drawn.length) continue
      const line = { box, top: y(Math.min(...drawn.map(r => r.top)) - 8), bottom: y(Math.max(...drawn.map(r => r.bottom)) + 8), right: x(Math.max(...drawn.map(r => r.right))), bars: [] }
      system.querySelectorAll('g.measure').forEach(m => {
        const r = staves(m)
        line.bars.push({ left: x(Math.min(...r.map(s => s.left))), right: x(Math.max(...r.map(s => s.right))) })
      })
      system.querySelectorAll('g.note').forEach(n => {
        const r = (n.querySelector('.notehead') ?? n).getBoundingClientRect()
        notes.set(n.id, n)
        places.set(n.id, { line, x: x(r.left + r.width / 2) })
      })
      lines.push(line)
    }
  }
  const ringing = new Set()
  const points = onsets.map(([beat, on, off]) => {
    off.forEach(id => ringing.delete(id))
    on.forEach(id => ringing.add(id))
    const heads = on.map(id => places.get(id)).filter(Boolean)
    return { beat, line: heads[0]?.line, x: Math.min(...heads.map(h => h.x)), notes: [...ringing].map(id => notes.get(id)).filter(Boolean) }
  })
  return { boxes, lines, points, starts: points.filter(p => p.line) }
}
let paper = null, shown = null
const engraved = new Map()
/** Engraving takes long, and people go back and forth between two versions. */
function engravedOnce(musicxml, gaps) {
  const pages = engraved.get(musicxml) ?? sheets(musicxml, gaps, song.title)
  engraved.delete(musicxml)
  engraved.set(musicxml, pages)
  if (engraved.size > 4) engraved.delete(engraved.keys().next().value)
  return pages
}
const hitAt = bar => document.querySelector(`.hit[data-bar="${bar}"]`)
/** The bar that stayed in its place when the score was last drawn, and how far that was scrolled then. */
let held = null
addEventListener('resize', () => { held = null })
/** The bar that sounds or else the chosen one if it can be seen, or else the first that can. */
function anchor() {
  const view = $('score').getBoundingClientRect(), seen = bar => { const r = hitAt(bar)?.getBoundingClientRect(); return r && r.bottom > view.top && r.top < view.bottom ? r.top : null }
  const sounding = paper.sounding && state.barBeats.findLastIndex(b => b <= paper.sounding.beat + 0.01)
  // The first bar of a line is an earlier one in every other version, so the score would creep back with each change.
  const same = held?.scroll === $('score').scrollTop ? held : null
  for (const bar of [...[sounding, picked, same?.bar].filter(b => b != null), ...Array(state.bars).keys()]) {
    const top = seen(bar)
    // Near an end it may not have reached its place, which it does in the next version.
    if (top != null) return bar === same?.bar ? same : { bar, top }
  }
}
let asked = 0
async function drawScore() {
  const mine = ++asked
  const { musicxml, gaps } = await call('score', { passage: { first: 0, count: state.bars, preview: preview() }, against: against() })
  // Something else may have been chosen while this was written.
  if (mine !== asked) return
  const { pages, onsets } = engravedOnce(musicxml, gaps)
  if (shown === musicxml) return
  shown = musicxml
  const kept = paper && anchor()
  if (paper) clearHead(paper)
  const boxes = pages.map((_, i) => $('score').children[i] ?? $('score').appendChild(element('div', { className: 'page' })))
  while ($('score').children.length > pages.length) $('score').lastChild.remove()
  paper = show(boxes, { pages, onsets })
  let bar = 0
  for (const line of paper.lines) for (const { left, right } of line.bars) line.box.append(area(bar++, line, left, right))
  mark()
  // Versions do not break their lines at the same bars.
  if (kept) {
    $('score').scrollTop += hitAt(kept.bar).getBoundingClientRect().top - kept.top
    held = { ...kept, scroll: $('score').scrollTop }
  }
}
// Clickable areas lie over the engraving because staves have no fill to click on.
function area(bar, line, left, right) {
  const hit = element('div', { className: 'hit', tabIndex: 0, title: `${letterOf(sectionAt(bar))} · ${t('play.from-here')}`, onclick: () => pick(bar), ondblclick: () => playFrom(bar), onkeydown: e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pick(bar) } } })
  Object.assign(hit.style, { left: `${left * 100}%`, width: `${(right - left) * 100}%`, top: `${line.top * 100}%`, height: `${(line.bottom - line.top) * 100}%` })
  hit.dataset.bar = bar
  hit.setAttribute('role', 'button')
  hit.setAttribute('aria-label', t('editor.bar', { bar: numberOf(bar) }))
  return hit
}
// Notes are not spaced evenly in time, so the line moves between the places where notes start.
function showHead(score, beat, beats) {
  const i = Math.max(0, score.starts.findLastIndex(p => p.beat <= beat + 0.01)), now = score.starts[i], after = score.starts[i + 1]
  if (!now) return
  const next = after?.line === now.line ? after : { beat: after?.beat ?? beats, x: now.line.right }
  const x = now.x + (next.x - now.x) * Math.max(0, Math.min(1, (beat - now.beat) / Math.max(next.beat - now.beat, 0.01)))
  score.head ??= element('div', { className: 'head' })
  if (score.head.parentNode !== now.line.box) now.line.box.append(score.head)
  Object.assign(score.head.style, { left: `${x * 100}%`, top: `${now.line.top * 100}%`, height: `${(now.line.bottom - now.line.top) * 100}%` })
  const ringing = score.points.findLast(p => p.beat <= beat + 0.01)
  if (score.sounding !== ringing) {
    score.sounding?.notes.forEach(n => n.classList.remove('sounding'))
    ringing?.notes.forEach(n => n.classList.add('sounding'))
    score.sounding = ringing
  }
  return now.line
}
function clearHead(score) {
  score.head?.remove()
  score.sounding?.notes.forEach(n => n.classList.remove('sounding'))
  score.sounding = null
}
/** Shows on the score which bars a choice is about. */
function mark() {
  document.querySelectorAll('.edge').forEach(e => e.remove())
  const sections = picked == null ? [] : concerned().map(i => state.sections[i]), inside = bar => sections.some(s => s.first <= bar && bar < s.end)
  document.querySelectorAll('.hit').forEach(h => h.classList.toggle('on', inside(+h.dataset.bar)))
  let bar = 0
  for (const line of paper?.lines ?? []) {
    const from = line.bars.findIndex((_, i) => inside(bar + i))
    if (from >= 0) {
      const edge = element('div', { className: from ? 'edge inside' : 'edge' })
      Object.assign(edge.style, { left: `${line.bars[from].left * 100}%`, top: `${line.top * 100}%`, height: `${(line.bottom - line.top) * 100}%` })
      line.box.append(edge)
    }
    bar += line.bars.length
  }
}

// What the score shows besides the notes
/** `extras` is what is saved, `wanted` the last click on each that is not saved yet. */
let extras, saving = Promise.resolve()
const wanted = {}
const extraOf = box => box.dataset.extra
async function showExtra(box, click) {
  const extra = extraOf(box)
  // A later click is waiting.
  if (wanted[extra] !== click) return
  try {
    if (click.shown === extras[extra]) return
    await invoke('show_extra', { extra, shown: click.shown })
    extras[extra] = click.shown
  } catch (e) {
    if (wanted[extra] === click) box.checked = extras[extra]
    throw e
  } finally {
    if (wanted[extra] === click) delete wanted[extra]
  }
  while (busy) await busy
  await drawScore()
}
document.querySelectorAll('[data-extra]').forEach(box => {
  // One after the other, so that the last click is what is saved.
  box.onchange = () => {
    const click = wanted[extraOf(box)] = { shown: box.checked }
    saving = saving.then(() => showExtra(box, click)).catch(fail)
  }
})
$('shown').addEventListener('beforetoggle', e => {
  if (e.newState !== 'open') return
  document.querySelectorAll('[data-extra]').forEach(box => {
    const why = state.lacking[extraOf(box)], about = box.parentNode.querySelector('small')
    box.disabled = !!why
    box.checked = (wanted[extraOf(box)]?.shown ?? extras[extraOf(box)]) && !why
    about.textContent = t(why ?? about.dataset.text)
  })
  $('chords-anew').hidden = state.lacking.chord_names !== 'chords.anew'
})

// Sound
/** `playing.at` is the second to go on from. */
let playing = null, paused = false, preparing = false, shownLine = null
const sounds = new Map()
async function soundOf(passage) {
  const key = JSON.stringify([open.version, passage, levels()])
  if (!sounds.has(key)) sounds.set(key, URL.createObjectURL(new Blob([await call('sound', { passage })], { type: 'audio/wav' })))
  for (const old of [...sounds.keys()].slice(0, -4)) {
    URL.revokeObjectURL(sounds.get(old))
    sounds.delete(old)
  }
  return sounds.get(key)
}
async function play(first, count) {
  stop()
  playing = { first, count, at: 0 }
  await sound()
}
/** Makes what is shown sound. If something is playing already, it goes on from the same place. */
async function sound() {
  const mine = playing
  if (!mine || paused) return
  const now = preview()
  preparing = player.paused
  drawPlay()
  const url = await soundOf({ first: mine.first, count: mine.count, preview: now })
  if (playing !== mine || paused || JSON.stringify(preview()) !== JSON.stringify(now)) return
  preparing = false
  if (player.src !== url || player.paused) {
    const at = player.paused ? mine.at : player.currentTime
    if (player.src !== url) player.src = url
    player.currentTime = at
  }
  await player.play().catch(e => { if (e.name !== 'AbortError') throw e })
  drawPlay()
}
function pause() {
  if (!player.paused) playing.at = player.currentTime
  paused = true
  preparing = false
  player.pause()
  drawPlay()
}
function resume() {
  paused = false
  return sound()
}
function stop() {
  playing = null
  paused = false
  preparing = false
  player.pause()
  clearHeads()
  drawPlay()
}
player.onended = stop
function clearHeads() {
  if (paper) clearHead(paper)
  shownLine = null
}
function follow() {
  requestAnimationFrame(follow)
  const at = paused ? playing.at : player.currentTime
  if (!playing || !paper || !at || player.paused && !paused) return
  const starts = state.barBeats, clock = state.beatSeconds, total = clock.length - 1
  const from = starts[playing.first], until = starts[playing.first + playing.count] ?? total
  const seconds = clock[from] + at
  const i = Math.min(total - 1, Math.max(0, clock.findLastIndex(s => s <= seconds)))
  const beat = i + (seconds - clock[i]) / (clock[i + 1] - clock[i])
  // The sound rings on after the last beat.
  if (beat >= until) return clearHeads()
  const line = showHead(paper, beat, total)
  if (line && shownLine !== line) {
    shownLine = line
    if (paused) return
    const r = paper.head.getBoundingClientRect(), m = $('score').getBoundingClientRect()
    if (r.top < m.top || r.bottom > m.bottom) paper.head.scrollIntoView({ block: 'center', behavior: 'smooth' })
  }
}
const playFrom = bar => play(bar, state.bars - bar).catch(fail)
const ICONS = { play: 'M7 4.5v15L20 12z', pause: 'M6 5h4v14H6zM14 5h4v14h-4z' }
function drawPlay() {
  $('play').innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${ICONS[playing && !paused ? 'pause' : 'play']}"/></svg>`
  $('play').append(t(preparing ? 'play.preparing' : paused ? 'play.resume' : playing ? 'play.pause' : picked == null || !asSection && !numberOf(picked) ? 'play.start' : asSection ? 'play.section' : 'play.from-bar', { bar: numberOf(picked), section: picked == null ? '' : letterOf(chosen()) }))
  $('stop').disabled = !playing
}
$('all').onclick = () => playFrom(0)
$('stop').onclick = stop
$('play').onclick = () => {
  if (paused) return resume().catch(fail)
  if (playing) return pause()
  // What was clicked is what is heard.
  if (picked != null && asSection) play(picked, state.sections[chosen()].end - picked).catch(fail)
  else playFrom(picked ?? 0)
}

// Choosing
/** Draws everything that depends on what is chosen. */
async function refresh() {
  drawMap()
  drawSide()
  drawFooter()
  mark()
  await drawScore()
  await sound()
}
function pick(bar, section = false) {
  // Whoever chooses another place wants to hear that one.
  if (paused) stop()
  const same = bar != null && picked != null && sectionAt(bar) === chosen()
  picked = bar
  asSection = section
  drawPlay()
  if (same) return
  trial = null
  before = null
  alone = false
  refresh().catch(fail)
}
function tryOut(stage) {
  trial = stage === currentStage() ? null : stage
  showNew = true
  before = null
  refresh().catch(fail)
}
function drawMap() {
  const at = $('map').scrollLeft, changed = trial == null ? [] : concerned(), focused = document.activeElement?.closest?.('#map') && document.activeElement.dataset.section
  const button = (section, name, about, title) => {
    const on = section == null ? picked == null : picked != null && concerned().includes(section)
    const b = element('button', { title, className: [on && 'on', section == null && 'whole', section != null && changed.includes(section) && 'changed'].filter(Boolean).join(' '), onclick: () => {
      pick(section == null ? null : state.sections[section].first, section != null)
      if (section != null) hitAt(state.sections[section].first)?.scrollIntoView({ block: 'center' })
    } }, element('b', { textContent: name }), element('span', { textContent: about }))
    b.dataset.section = section ?? 'all'
    b.ariaPressed = on
    return b
  }
  const sections = state.sections.map((s, i) => {
    const { first, end } = rangeOf(s), stage = changed.includes(i) ? trial : s.stage, own = stage >= state.stages.length && changed.includes(i) ? chosen() : i
    const b = button(i, `${letterOf(i)} ${first}–${end}`, styleName(stage, own ?? i), barsOf(s))
    b.style.flexGrow = s.end - s.first
    return b
  })
  $('map').replaceChildren(button(null, t('editor.whole'), t('editor.difficulty', { n: state.difficulty }), ''), ...sections)
  $('map').scrollLeft = at
  if (focused) $('map').querySelector(`[data-section="${focused}"]`).focus()
}
function drawSide() {
  const box = $('side'), at = box.scrollTop, section = chosen(), s = state.sections[section], now = currentStage(), focused = document.activeElement?.name === 'stage'
  const difficulties = s?.stageDifficulties ?? state.arrangements.stageDifficulties
  const choice = (stage, about, difficulty) => element('label', { className: 'choice' },
    element('input', { type: 'radio', name: 'stage', checked: stage === (trial ?? now), onchange: () => tryOut(stage) }),
    element('b', { textContent: styleName(stage, section) }), element('small', { textContent: about }),
    element('i', { textContent: `${stage === now ? `${t('editor.now')} · ` : ''}${difficulty.toFixed(1)}`, title: t('editor.difficulty', { n: difficulty }) }))
  const stages = (...all) => all.map(stage => choice(stage, t(ABOUT[stage]), difficulties[stage]))
  box.replaceChildren(element('h2', { textContent: s ? letterOf(section) : t('editor.whole') }))
  if (!s) box.append(element('p', { className: 'note', textContent: t(now == null ? 'editor.mixed' : 'editor.pick-section') }))
  else {
    box.append(element('p', { className: 'note', textContent: concerned().map(i => barsOf(state.sections[i])).join(', ') }))
    if (s.same.length) box.append(element('label', { className: 'together' },
      element('input', { type: 'checkbox', checked: !alone, onchange: e => { alone = !e.target.checked; refresh().catch(fail) } }), t('editor.together', { n: s.same.length + 1 })))
  }
  const left = note => element('h3', {}, t('editor.left-hand'), element('span', { textContent: ` · ${note}` }))
  box.append(element('h3', { textContent: t('editor.levels') }), ...stages(0, 8, 10))
  box.append(left(t('editor.right-easy')), ...stages(5, 6, 7))
  if (s) {
    const proposed = s.proposals.map((p, i) => choice(state.stages.length + i, '', p.difficulty))
    // They come three at a time, the easiest of them first. The latest three go on top.
    const rounds = Array.from({ length: Math.ceil(proposed.length / 3) }, (_, i) => proposed.slice(3 * i, 3 * i + 3)).reverse().flat()
    box.append(element('h3', { textContent: t('editor.ideas') }), ...rounds, element('button', { textContent: t('editor.more-ideas'), onclick: () => propose(section).catch(fail) }))
  } else if (state.uneven.length && !state.matched) {
    box.append(element('h3', { textContent: t('editor.uneven', { n: state.uneven.length }) }),
      element('button', { textContent: t('editor.match'), onclick: () => change('match_others', {}, t('editor.matched')).catch(fail) }))
  }
  if (focused) box.querySelector('[name=stage]:checked')?.focus({ preventScroll: true })
  box.scrollTop = at
}
function drawFooter() {
  $('old').disabled = $('new').disabled = trial == null
  $('old').ariaPressed = trial != null && !showNew
  $('new').ariaPressed = trial != null && showNew
  $('apply').disabled = trial == null
  $('apply').textContent = trial == null ? t('editor.choose') : t('editor.apply', { place: target() })
  $('undo').disabled = !state.arrangements.undoable
  $('redo').disabled = !state.arrangements.redoable
  $('save').disabled = !state.arrangements.unsaved
  $('rename').disabled = state.arrangements.open == null
  $('delete').disabled = state.arrangements.open == null && !isEarlier(open.version)
  drawOffer()
}
async function propose(section) {
  if (proposing) return
  proposing = true
  try { state = await call('propose', { section, wanted: null }) } finally { proposing = false }
  drawSide()
}
$('old').onclick = () => { showNew = false; refresh().catch(fail) }
$('new').onclick = () => { showNew = true; refresh().catch(fail) }
$('apply').onclick = () => {
  const text = `${target()} → ${styleName(trial, chosen())}`
  change('set_stage', { stage: trial, section: chosen(), everywhere: !alone }, text).catch(fail)
}
const undo = () => { if (state.arrangements.undoable) change('undo', {}, t('editor.undone')).catch(fail) }
const redo = () => { if (state.arrangements.redoable) change('redo', {}, t('editor.redone')).catch(fail) }
$('undo').onclick = $('toast').lastElementChild.onclick = undo
$('redo').onclick = redo
// Elsewhere this is the Windows key, whose shortcuts belong to the system.
const isMac = navigator.platform.startsWith('Mac')
addEventListener('keydown', e => {
  const key = e.key.toLowerCase(), asking = document.querySelector('dialog[open]'), command = e.ctrlKey || isMac && e.metaKey
  if (command && key === 's') {
    e.preventDefault()
    if (!asking) saveVersion().catch(fail)
  }
  if (asking) return
  if (e.key === 'Escape' && trial != null && !document.querySelector(':popover-open')) tryOut(currentStage())
  if (command && (key === 'z' || key === 'y')) {
    e.preventDefault()
    if (key === 'y' || e.shiftKey) redo()
    else undo()
  }
  if (e.key === ' ' && !e.target.closest('button, select, .hit, .together, #shown')) {
    e.preventDefault()
    $('play').click()
  }
})
/** Runs one change at a time. */
async function alter(work) {
  let done
  busy = new Promise(r => { done = r })
  try { await work() } finally {
    busy = null
    done()
  }
}
/** Changes what is shown. With a `text` it is a change of notes, which are marked and can be taken back. */
async function change(command, args, text) {
  // The list may already show what was asked for.
  if (busy) return listArrangements()
  await alter(async () => {
    const old = levels(), wanted = trial
    state = await call(command, args)
    // Another one may have been chosen while the notes were changed.
    if (!text || trial === wanted || trial === currentStage()) trial = null
    showNew = true
    before = text && trial == null ? old : null
    listArrangements()
    if (text) toast(text, command !== 'undo' && command !== 'redo')
    await refresh()
  })
}
/** Changes what is saved. The notes stay, and so does what is being tried out. */
async function store(command, args = {}) {
  while (busy) await busy
  await alter(async () => {
    state = await call(command, args)
    listArrangements()
    drawFooter()
  })
}

// The full and the short version and all arrangements made from them are versions of the song in one list. The app keeps
// what was made from the full and from the short one apart, because they do not have the same bars. Those that the song
// had before it was written anew are called `full-old` and the like.
const ORIGINALS = { full: 'version.full', short: 'version.short' }
const shelves = {}
const isEarlier = version => !(version in ORIGINALS)
const kindOf = version => version.split('-')[0]
const original = version => t(ORIGINALS[kindOf(version)]) + version.slice(kindOf(version).length)
const nameOf = (version, index) => {
  if (index == null) return original(version)
  const { name, number } = shelves[version].all[index]
  return name || t('version.numbered', { n: number })
}
/** Long names are cut, so that the words after them can be read in the list at its narrowest. */
function unsaved(name) {
  const pen = document.createElement('canvas').getContext('2d'), letters = [...name]
  pen.font = getComputedStyle($('arrangement')).font
  const text = () => t('version.unsaved', { name: letters.join('') + (letters.length < [...name].length ? '…' : '') })
  while (letters.length > 1 && pen.measureText(text()).width > 185) letters.pop()
  return text()
}
function called(version, { number, name, stage, difficulty }) {
  const from = kindOf(version) === 'short' ? [t(ORIGINALS.short)] : []
  const about = name ? from : [...from, stage == null ? t('version.mixed') : styleName(stage)]
  return `${name || t('version.numbered', { n: number })}${about.length ? ` (${about.join(', ')})` : ''} · ${t('editor.difficulty', { n: difficulty })}`
}
function versions() {
  const shown = [...Object.keys(ORIGINALS), ...song.earlier.map(e => e.name)].filter(version => shelves[version])
  const isHidden = version => song.earlier.some(e => e.name === version && e.hidden)
  return [...shown.filter(version => !isHidden(version)).map(version => ({ version, index: null, text: `${original(version)} · ${t('editor.difficulty', { n: shelves[version].originalDifficulty })}` })),
    ...shown.flatMap(version => shelves[version].all.map((a, index) => ({ version, index, number: a.number, text: called(version, a) }))).sort((a, b) => a.number - b.number)]
}
const isUnsaved = v => shelves[v.version].unsaved && shelves[v.version].open === v.index
const isOpen = v => v.version === open.version && v.index === state.arrangements.open
const current = () => versions().find(isOpen).text
const openName = () => nameOf(open.version, state.arrangements.open)
/** The open one with what is unsaved. */
function changed() {
  const all = new Set(levels()), stage = [...all][0], index = state.arrangements.open
  const now = { stage: all.size === 1 && stage < state.stages.length ? stage : null, difficulty: state.difficulty }
  if (index != null) return called(open.version, { ...state.arrangements.all[index], ...now })
  return `${openName()} (${now.stage == null ? t('version.mixed') : styleName(now.stage)}) · ${t('editor.difficulty', { n: now.difficulty })}`
}
function listArrangements() {
  shelves[open.version] = state.arrangements
  $('arrangement').replaceChildren(...versions().map(v => element('option', { value: JSON.stringify([v.version, v.index]), textContent: isUnsaved(v) ? unsaved(nameOf(v.version, v.index)) : v.text, selected: isOpen(v) })))
  $('arrangement').title = state.arrangements.unsaved ? t('version.unsaved', { name: openName() }) : current()
}
async function openVersion(version, index) {
  if (busy) return listArrangements()
  // It is about the version that is left.
  hush()
  if (state.arrangements.unsaved) {
    // The present one stays until this is answered.
    listArrangements()
    const answer = await ask('leaving')
    if (!answer || answer === 'save' && !await saveVersion()) return listArrangements()
  }
  const before = open.version, left = state.arrangements
  stop()
  // The full and the short version do not have the same bars.
  if (version !== before) picked = held = null
  trial = null
  open.version = version
  try {
    await change('open_arrangement', { index })
    localStorage.setItem(`version:${open.id}`, version)
  } catch (e) {
    open.version = before
    listArrangements()
    throw e
  }
  // The other one is kept apart and still has what was not to be saved.
  if (version !== before && left.unsaved) {
    shelves[before] = (await invoke('open_arrangement', { open: { id: open.id, version: before }, index: left.open })).arrangements
    listArrangements()
  }
}
$('arrangement').ariaLabel = t('version.title')
$('arrangement').onchange = () => openVersion(...JSON.parse($('arrangement').value)).catch(e => { listArrangements(); fail(e) })
$('menu').addEventListener('click', () => $('menu').hidePopover())
/** Shows a dialog and waits for the value of the button that closes it, which is empty if it is left. */
function ask(id) {
  const dialog = $(id)
  dialog.returnValue = ''
  dialog.showModal()
  return new Promise(r => dialog.addEventListener('close', () => r(dialog.returnValue), { once: true }))
}
for (const id of ['naming', 'leaving', 'anew', 'deleting']) $(id).querySelector('[type=button]').onclick = () => $(id).close()
/** Asks for a name: null if the field is empty, undefined if the question is left. */
async function askName(title, about, field) {
  $('naming-title').textContent = title
  $('naming-about').textContent = about
  Object.assign($('called'), field)
  return await ask('naming') ? $('called').value.trim() || null : undefined
}
const STAYS = { full: 'version.full-stays', short: 'version.short-stays' }
/** Whether it was saved. */
async function saveAsNew() {
  while (busy) await busy
  // Whoever presses the keys twice is asked once.
  if (document.querySelector('dialog[open]')) return false
  const { open: index, next } = state.arrangements
  const name = await askName(t('version.save-new'), t(index == null && STAYS[open.version] || 'version.open-stays'), versionField(next))
  if (name === undefined) return false
  await store('save_new_arrangement', { name })
  toast(t('version.saved', { name: current() }))
  return true
}
/** Saves the changes to the open version, or to a new one if it is an original. Says whether it did. */
async function saveVersion() {
  while (busy) await busy
  if (!state.arrangements.unsaved) return true
  if (state.arrangements.open == null) return saveAsNew()
  await store('save_arrangement')
  toast(t('version.updated'))
  return true
}
$('save').onclick = () => saveVersion().catch(fail)
$('save-new').onclick = () => saveAsNew().catch(fail)
async function deleteVersion() {
  const { open: index, all } = state.arrangements
  $('deleting-title').textContent = t('version.ask-delete', { name: openName() })
  $('deleting-about').textContent = index == null && all.length ? t('version.arrangements-stay') : ''
  if (!await ask('deleting')) return
  hush()
  if (!isEarlier(open.version)) return change('delete_arrangement')
  await call(index == null ? 'delete_earlier' : 'delete_arrangement')
  openFull()
}
$('delete').onclick = () => deleteVersion().catch(fail)
function openFull() {
  localStorage.setItem(`version:${open.id}`, 'full')
  location.replace(`editor.html?id=${open.id}&version=full`)
}

// Writing the song anew
function drawOffer() {
  $('offer').hidden = !state.offer
  if (state.offer) $('offer').firstElementChild.textContent = t(state.offer.hears ? 'anew.offer-slow' : 'anew.offer')
}
async function writeAnew() {
  const { hears, unsaved, label } = state.offer
  const names = Object.keys(ORIGINALS).filter(version => version === 'full' || song.short).map(version => original(`${version}-${label}`))
  const about = [t('anew.keep-about', { names: names.join(t('list.separator')) }), t('anew.overwrite-about'), t('anew.arrangements-stay')]
  $('anew-about').textContent = [...about, ...unsaved ? [t('anew.unsaved')] : []].join('\n')
  const answer = await ask('anew')
  if (!answer) return
  while (busy) await busy
  stop()
  await alter(async () => {
    document.body.inert = true
    try {
      await invoke('write_anew', { id: open.id, keep: answer === 'keep' })
      $('offer').firstElementChild.textContent = `${t('step.arranging')}…`
      if (!hears && await isWritten()) return openFull()
      // It takes long. The list shows how far it is, and asks for the models if they are missing.
      if (hears) localStorage.setItem('ask', 'yes')
      location.href = 'index.html'
    } catch (e) {
      document.body.inert = false
      state = await call('state')
      drawOffer()
      throw e
    }
  })
}
/** Waits until the new score is there. False if other songs come first. */
async function isWritten() {
  for (;;) {
    await new Promise(r => setTimeout(r, 400))
    const now = (await invoke('songs')).find(s => s.id === open.id)
    if (now.state === 'failed') throw now.error
    if (now.state !== 'working') return now.state === 'ready'
  }
}
$('write').onclick = $('chords-anew').onclick = () => writeAnew().catch(fail)
$('decline').onclick = async () => {
  try {
    await invoke('decline_offer', { id: open.id })
    await store('state')
  } catch (e) { fail(e) }
}
/** The field for the name of a version. The automatic name shows through while it is empty. */
const versionField = (number, name = '') => ({ value: name, placeholder: t('version.numbered', { n: number }), required: false, pattern: '.*', maxLength: 60 })
async function rename() {
  const now = state.arrangements.all[state.arrangements.open]
  const name = await askName(t('version.name'), t('version.name-about'), versionField(now.number, now.name ?? ''))
  if (name !== undefined) await store('rename_arrangement', { name })
}
$('rename').onclick = () => rename().catch(fail)
async function retitle() {
  // Spaces alone are no title.
  const title = await askName(t('song.rename'), t('song.rename-about'), { value: song.title, placeholder: '', required: true, pattern: '.*\\S.*', maxLength: 150 })
  if (!title) return
  await invoke('set_title', { id: open.id, title })
  $('name').textContent = song.title = title
  await drawScore()
}
$('retitle').onclick = () => retitle().catch(fail)

async function save(extension, write) {
  const name = await call('file_name', { arrangement: state.arrangements.unsaved ? changed() : current() })
  const path = await window.__TAURI__.dialog.save({ defaultPath: `${name}.${extension}`, filters: [{ name: t(extension === 'pdf' ? 'save.pdf-files' : 'save.musicxml-files'), extensions: [extension] }] })
  if (!path) return
  toast(t('save.saving'))
  await write(path)
  toast(t('save.saved', { path }))
}
$('musicxml').onclick = () => save('musicxml', path => call('save_musicxml', { path })).catch(fail)
// What is only being tried out is not saved.
$('pdf').onclick = () => save('pdf', async path => {
  const { musicxml, gaps } = await call('score', { passage: { first: 0, count: state.bars } })
  await invoke('save_pdf', { pages: engravedOnce(musicxml, gaps).pages, title: song.title, path })
}).catch(fail)

follow()
;(async () => {
  const [found, songs, shown] = await Promise.all([call('state'), invoke('songs'), invoke('extras'), engraver])
  state = found
  extras = shown
  $('view').disabled = false
  song = songs.find(s => s.id === open.id)
  $('name').textContent = song.title
  listArrangements()
  drawPlay()
  await refresh()
  for (const version of ['full', ...song.short ? ['short'] : [], ...song.earlier.map(e => e.name)]) {
    shelves[version] ??= await invoke('arrangements', { open: { id: open.id, version } })
    listArrangements()
  }
})().catch(fail)
