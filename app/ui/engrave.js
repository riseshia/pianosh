// Draw MusicXML with Verovio.
import { lineStarts } from './lines.js'
import { t } from './text.js'

let toolkit
export const engraver = new Promise(resolve => {
  const make = () => { toolkit = new verovio.toolkit(); resolve() }
  // Verovio tells only once that it is ready, which may have been before this. Until then it cannot make a toolkit.
  try { make() } catch { verovio.module.onRuntimeInitialized = make }
})
const MEI = 'http://www.music-encoding.org/ns/mei', XML = 'http://www.w3.org/XML/1998/namespace'
const GAP = 'reading-gap-'

// The chord, beam or tuplet that begins with this note, or null inside a beam, where Verovio ignores the space.
function outermost(note) {
  while (['chord', 'beam', 'tuplet'].includes(note.parentNode.localName)) {
    if (note.parentNode.localName !== 'chord' && note.parentNode.firstElementChild !== note) return null
    note = note.parentNode
  }
  return note
}
// Verovio has no element for white space, but an accidental takes up room in all staves at once. It is drawn even when
// marked invisible, so `page` takes it out again.
function addGaps(mei, beats) {
  if (!beats.length) return
  const starting = new Map(toolkit.renderToTimemap().filter(e => e.on).map(e => [e.qstamp.toFixed(3), e.on]))
  const byId = new Map([...mei.querySelectorAll('note')].map(e => [e.getAttributeNS(XML, 'id'), e]))
  beats.forEach((beat, number) => {
    // Notes of the other hand can carry the gap when a beam runs across this position in one of them.
    const place = (starting.get(beat.toFixed(3)) ?? []).map(id => byId.get(id)).filter(Boolean).map(outermost).find(Boolean)
    if (!place) return
    // In the middle of the staff, or it would leave ledger lines behind.
    const low = place.closest('staff').getAttribute('n') === '2'
    for (const half of 'ab') {
      const space = mei.createElementNS(MEI, 'accid')
      space.setAttributeNS(XML, 'xml:id', `${GAP}${number}${half}`)
      Object.entries({ accid: 's', ...(low ? { ploc: 'd', oloc: '3' } : { ploc: 'b', oloc: '4' }) }).forEach(([k, v]) => space.setAttribute(k, v))
      place.parentNode.insertBefore(space, place)
    }
  })
}
// Verovio puts each finger number over its own note. Notes a second apart lie side by side, and their numbers would too,
// so that nobody could tell their order.
function stackFingers(mei) {
  const chords = new Map([...mei.querySelectorAll('chord > note')].map(e => [`#${e.getAttributeNS(XML, 'id')}`, e.parentNode]))
  for (const number of mei.querySelectorAll('fing')) {
    const chord = chords.get(number.getAttribute('startid'))
    if (!chord) continue
    const id = `#${chord.getAttributeNS(XML, 'id')}`
    number.setAttribute('startid', id)
    // The first is drawn next to the staff, which is the highest of those below.
    if (number.getAttribute('place') !== 'below') continue
    let first = number
    while (first.previousElementSibling?.getAttribute('startid') === id) first = first.previousElementSibling
    first.before(number)
  }
}
const page = number => toolkit.renderToSVG(number).replace(new RegExp(`<g id="${GAP}[^"]*"[^>]*>[\\s\\S]*?</g>`, 'g'), '')

function load(options, musicxml, gaps) {
  toolkit.resetOptions()
  toolkit.setOptions({ footer: 'none', svgViewBox: true, ...options })
  if (!toolkit.loadData(musicxml)) throw new Error(t('error.draw'))
  const mei = new DOMParser().parseFromString(toolkit.getMEI(), 'text/xml')
  addGaps(mei, gaps)
  stackFingers(mei)
  toolkit.loadData(new XMLSerializer().serializeToString(mei))
}

// The notes that begin and end at each beat, for following the score.
const onsets = () => toolkit.renderToTimemap().map(e => [e.qstamp, e.on ?? [], e.off ?? []])

const HANGUL = /[\uac00-\ud7a3]/
const FONTS = [
  [HANGUL, 'Malgun Gothic, Apple SD Gothic Neo, Noto Sans CJK KR, sans-serif'],
  [/[\u3000-\u9fff\uff00-\uffef]/, 'Meiryo, Hiragino Sans, Noto Sans CJK JP, sans-serif'],
  [/^/, 'Segoe UI, Helvetica Neue, Noto Sans, sans-serif'],
]
const ruler = document.createElement('canvas').getContext('2d')
// The colour that the core gives to notes that differ from another version.
const CHANGED = '#D9540B'
/** Leaves the colour to the style sheet, so that saved scores are black. */
function markChanges(svg) {
  svg.querySelectorAll(`[color='${CHANGED}']`).forEach(e => { e.removeAttribute('color'); e.removeAttribute('fill'); e.classList.add('changed') })
  // Stems and beams do not belong to a note.
  svg.querySelectorAll('g.chord, g.beam').forEach(e => { if ([...e.querySelectorAll('g.note')].every(n => n.classList.contains('changed'))) e.classList.add('changed') })
}
const LINES = 6, WIDTH = 2100, SIDE = 150
const svg = text => new DOMParser().parseFromString(text, 'image/svg+xml')
/** How wide each bar is before Verovio stretches it to fill a line. */
function barWidths() {
  toolkit.setOptions({ breaks: 'none' })
  toolkit.redoLayout()
  return [...svg(toolkit.renderToSVG(1)).querySelectorAll('g.measure')].map(measure => {
    const [, from, to] = measure.querySelector('.staff > path').getAttribute('d').match(/^M(\S+) \S+ L(\S+)/)
    return to - from
  })
}
/** Begins sections with a line and turns the page after every sixth line. Verovio only fills pages as far as they go. */
function breakLines() {
  const pages = Array.from({ length: toolkit.getPageCount() }, (_, i) => [...svg(toolkit.renderToSVG(i + 1)).querySelectorAll('g.system')])
  // Lines with many ledger lines may be too high for six of them.
  const most = Math.min(LINES, ...pages.slice(0, -1).map(systems => systems.length))
  const mei = new DOMParser().parseFromString(toolkit.getMEI(), 'text/xml')
  const bars = [...mei.querySelectorAll('measure')], numbers = new Map(bars.map((e, i) => [e.getAttributeNS(XML, 'id'), i]))
  const usual = pages.flat().map(system => numbers.get(system.querySelector('g.measure').id))
  const sections = bars.flatMap((e, i) => e.querySelector('reh') ? [i] : [])
  const starts = sections.length ? lineStarts(barWidths(), usual, sections) : usual
  starts.forEach((bar, i) => {
    if (!i) return
    let first = bars[bar]
    // A new meter belongs to the line it begins.
    while (first.previousElementSibling?.localName === 'scoreDef') first = first.previousElementSibling
    first.parentNode.insertBefore(mei.createElementNS(MEI, i % most ? 'sb' : 'pb'), first)
  })
  toolkit.setOptions({ breaks: 'encoded', spacingSystem: 14 })
  toolkit.loadData(new XMLSerializer().serializeToString(mei))
}

/** A4 pages of a whole score. */
export function sheets(musicxml, gaps, title) {
  load({ pageWidth: WIDTH, pageHeight: 2970, pageMarginLeft: SIDE, pageMarginRight: SIDE, pageMarginTop: 100, pageMarginBottom: 100, scale: 100, unit: 7, justifyVertically: true, bottomMarginHeader: 2 }, musicxml, gaps)
  breakLines()
  const pages = Array.from({ length: toolkit.getPageCount() }, (_, i) => {
    const svg = new DOMParser().parseFromString(page(i + 1), 'image/svg+xml')
    markChanges(svg)
    // Verovio lets a letter touch the stem in the tempo mark below it.
    svg.querySelectorAll('.reh').forEach(e => e.setAttribute('transform', 'translate(0 -70)'))
    // The PDF writer loses the place of nested text, and takes letters a font lacks from any other, so each script is
    // a text of its own.
    const write = (words, x, y, size, share) => {
      const runs = (words.match(/[\u3000-\u9fff\uff00-\uffef]+|[^\u3000-\u9fff\uff00-\uffef]+/g) ?? []).map(run => ({ run, family: FONTS.find(([letters]) => letters.test(HANGUL.test(words) ? run : words))[1] }))
      const widths = runs.map(({ run, family }) => { ruler.font = `${size}px ${family}`; return ruler.measureText(run).width })
      let at = x - share * widths.reduce((a, b) => a + b, 0)
      return runs.map(({ run, family }, k) => {
        const text = svg.createElementNS('http://www.w3.org/2000/svg', 'text')
        Object.entries({ x: at, y, 'font-size': `${size}px`, 'font-family': family }).forEach(([name, value]) => text.setAttribute(name, value))
        text.textContent = run
        at += widths[k]
        return text
      })
    }
    svg.querySelector('.page-margin').append(...write(String(i + 1), 10 * (WIDTH - 2 * SIDE), -250, 330, 1))
    svg.querySelectorAll('.pgHead').forEach((head, k) => {
      if (i || k) return head.remove()
      const old = [...head.querySelectorAll('tspan[font-size]')].find(e => e.textContent.trim())
      const line = old?.closest('tspan[x]') ?? old?.closest('text')
      if (!line) return
      const middle = +line.getAttribute('x'), top = +line.getAttribute('y')
      head.replaceChildren(...write(title, middle, top, parseFloat(old.getAttribute('font-size')), 0.5))
    })
    return new XMLSerializer().serializeToString(svg)
  })
  return { pages, onsets: onsets() }
}
