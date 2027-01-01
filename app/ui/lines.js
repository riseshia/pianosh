// Where the lines of a score end.

const FEWEST_BARS = 3, MORE_LINES = 1.1
/**
 * The first bar of each line, so that sections begin with a line where the score stays as easy to turn and to read:
 * without lines of one or two bars, unless no more fit, and with hardly more lines than Verovio makes.
 *
 * Takes the width of each bar, the first bars of Verovio's lines, and those of the sections.
 */
export function lineStarts(widths, usual, sections) {
  const count = widths.length, wanted = new Set(sections)
  if ([...wanted].every(bar => usual.includes(bar))) return usual
  const width = (from, to) => widths.slice(from, to).reduce((a, b) => a + b, 0)
  // Verovio squeezes the bars of a line a little, so its fullest line shows how much fits.
  const room = Math.max(...usual.map((from, i) => width(from, usual[i + 1] ?? count)))
  // best[n][bar] is the cheapest way to write the bars before this one in n lines.
  let best = [{ cost: 0, starts: [] }]
  let found = null
  for (let lines = 1; lines <= Math.max(usual.length, Math.floor(usual.length * MORE_LINES)); lines++) {
    const next = []
    best.forEach(({ cost, starts }, from) => {
      let filled = 0
      for (let to = from + 1; to <= count; to++) {
        filled += widths[to - 1]
        if (filled > room && to > from + 1) break
        const short = to - from < FEWEST_BARS && (to < count ? filled + widths[to] <= room : from > 0)
        let now = cost + ((room - filled) / room) ** 2 + (short ? count : 0)
        for (let bar = from + 1; bar < to; bar++) now += wanted.has(bar)
        if (!(next[to]?.cost <= now)) next[to] = { cost: now, starts: [...starts, from] }
      }
    })
    best = next
    if (best[count] && !(found?.cost <= best[count].cost)) found = best[count]
  }
  return found?.starts ?? usual
}
