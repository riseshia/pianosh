// Puts the homepage together in target/site: the files of site/, and pages made from the documents of the repository.
import fs from 'node:fs'
import path from 'node:path'
import { Marked } from 'marked'

const repository = path.resolve(import.meta.dirname, '../..'), out = path.join(repository, 'target/site')
const SITE = 'https://riseshia.github.io/pianosh/', GITHUB = 'https://github.com/riseshia/pianosh/blob/main/'

const TEXTS = {
  en: {
    locale: 'en_US', home: '', otherName: '日本語', skip: 'Skip to content', contents: 'On this page', enlarge: 'Open the picture in full size',
    homeName: 'Home', guideName: 'User guide', licensesName: 'Third-party licenses', codeName: 'Source code (GitHub)',
    shareAlt: 'Two staves of piano music: the same bars as first arranged and made easier.',
    alerts: { NOTE: 'Note', TIP: 'Tip', IMPORTANT: 'Important', WARNING: 'Warning', CAUTION: 'Caution' },
  },
  ja: {
    locale: 'ja_JP', home: 'ja/', otherName: 'English', skip: '本文へ移動', contents: '目次', enlarge: '画像を大きく表示',
    homeName: 'トップページ', guideName: 'ユーザーガイド', licensesName: 'ほかのソフトウェアのライセンス', codeName: 'ソースコード（GitHub）',
    shareAlt: 'ピアノ譜が2段。同じ小節の、元の楽譜とやさしくした楽譜。',
    alerts: { NOTE: '補足', TIP: 'ヒント', IMPORTANT: '重要', WARNING: '注意', CAUTION: '警告' },
  },
}
const PAGES = [
  { source: 'docs/usage.md', at: 'guide/', lang: 'en', other: 'ja/guide/', title: 'User guide – pianosh', description: 'How to add a recording, choose an arrangement that suits your hands, and save the score with pianosh.' },
  { source: 'docs/usage.ja.md', at: 'ja/guide/', lang: 'ja', other: 'guide/', title: 'ユーザーガイド | pianosh', description: 'pianoshで録音を追加し、手に合う編曲を選んで、楽譜を保存するまでの手順を説明します。' },
  { source: 'THIRD_PARTY_LICENSES.md', at: 'licenses/', lang: 'en', other: 'ja/licenses/', title: 'Third-party licenses – pianosh', description: 'The software, sounds and models that pianosh uses, with their licenses.' },
  { source: 'THIRD_PARTY_LICENSES.md', at: 'ja/licenses/', lang: 'ja', written: 'en', other: 'licenses/', title: 'ほかのソフトウェアのライセンス | pianosh', description: 'pianoshが使っているソフトウェア、音源、モデルとそのライセンスの一覧です（英語）。', before: '<p>pianoshが使っているソフトウェアなどの一覧です。原文の英語で掲載しています。</p>' },
]

const escape = text => text.replace(/[&<>"]/g, c => `&#${c.charCodeAt(0)};`)
const relative = (from, to) => path.posix.relative(from, to).replace(/^$/, '.') + (to === '' || to.endsWith('/') ? '/' : '')
// The same names as on GitHub, so that links to a heading work in both places.
const slug = text => text.trim().toLowerCase().replace(/[^\p{L}\p{M}\p{N}\p{Pc}\- ]/gu, '').replaceAll(' ', '-')
const words = html => html.replace(/<[^>]*>/g, '')
const CJK = '[\\u3000-\\u9fff\\uff00-\\uffef]', BREAK = new RegExp(`(?<=${CJK})\\n(?=${CJK})`, 'g')

function copy(file, to) {
  fs.mkdirSync(path.dirname(path.join(out, to)), { recursive: true })
  fs.copyFileSync(path.join(repository, file), path.join(out, to))
  return to
}

/** Where a link in a document leads to on the site. */
function target(page, href) {
  if (href.startsWith('#')) return href
  const own = href.startsWith(GITHUB)
  if (/^[a-z]+:/i.test(href) && !own) return href
  const [link, hash] = (own ? href.slice(GITHUB.length) : href).split('#')
  const file = own ? link : path.posix.join(path.posix.dirname(page.source), link)
  const found = fs.statSync(path.join(repository, file), { throwIfNoEntry: false })
  if (!found) throw new Error(`${page.source}: there is no ${href}`)
  const made = PAGES.find(p => p.source === file && p.lang === page.lang) ?? PAGES.find(p => p.source === file)
  const end = hash ? `#${hash}` : ''
  if (made) return relative(page.at, made.at) + end
  if (/^docs\/images\/.*\.png$/.test(file)) return relative(page.at, copy(file, file.replace(/^docs\/images\//, 'images/guide/')))
  if (/^licenses\/.*\.txt$/.test(file)) return relative(page.at, copy(file, file))
  return `${GITHUB.replace('blob', found.isDirectory() ? 'tree' : 'blob')}${file}${end}`
}

function size(png) {
  const bytes = fs.readFileSync(png)
  return `width="${bytes.readUInt32BE(16)}" height="${bytes.readUInt32BE(20)}"`
}

function render(page) {
  const texts = TEXTS[page.lang], kind = page.source.startsWith('docs/') ? 'guide' : 'licenses', headings = [], used = new Map()
  const picture = ({ href, text }) => {
    if (/^[a-z]+:/i.test(href) || !href.endsWith('.png')) throw new Error(`${page.source}: ${href} is not a PNG in docs/images`)
    const src = target(page, href)
    return `<img src="${src}" ${size(path.join(out, page.at, src))} loading="lazy" alt="${escape(text)}">`
  }
  const alone = tokens => tokens.length === 1 ? tokens[0] : null
  const marked = new Marked({
    renderer: {
      heading({ tokens, depth }) {
        const html = this.parser.parseInline(tokens), name = slug(words(html).replace(/&[^;]+;/g, '')), before = used.get(name) ?? 0
        used.set(name, before + 1)
        const id = before ? `${name}-${before}` : name
        if (depth === 2) headings.push({ id, html: words(html) })
        return `<h${depth} id="${id}">${html}</h${depth}>\n`
      },
      paragraph({ tokens }) {
        const only = alone(tokens)
        // The header of the page has this link.
        if (only?.type === 'link' && PAGES.some(p => p.at === page.other && p.source === path.posix.join(path.posix.dirname(page.source), only.href))) return ''
        if (only?.type === 'image') return `<figure>${picture(only)}<figcaption><a href="${target(page, only.href)}">${texts.enlarge}</a></figcaption></figure>\n`
        return `<p>${this.parser.parseInline(tokens)}</p>\n`
      },
      link({ href, tokens }) { return `<a href="${escape(target(page, href))}">${this.parser.parseInline(tokens)}</a>` },
      image: picture,
      table(token) {
        const headed = token.header.some(c => c.text)
        const cell = (c, tag, label) => `<${tag}${c.align ? ` style="text-align:${c.align}"` : ''}${label ? ` data-label="${escape(label)}"` : ''}>${this.parser.parseInline(c.tokens)}</${tag.split(' ')[0]}>`
        const head = headed ? `<thead><tr>${token.header.map(c => cell(c, 'th scope="col"')).join('')}</tr></thead>` : ''
        const rows = token.rows.map(row => `<tr>${row.map((c, i) => cell(c, headed || i ? 'td' : 'th scope="row"', token.header[i].text)).join('')}</tr>`)
        return `<table>${head}<tbody>${rows.join('\n')}</tbody></table>\n`
      },
      blockquote({ tokens }) {
        const html = this.parser.parse(tokens), kind = html.match(/^<p>\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\]\n/)
        if (!kind) return `<blockquote>${html}</blockquote>\n`
        return `<div class="alert"><p><strong>${texts.alerts[kind[1]]}</strong></p>\n<p>${html.slice(kind[0].length)}</div>\n`
      },
    },
  })
  // Browsers would show a line break between Japanese sentences as a space.
  const html = marked.parse(fs.readFileSync(path.join(repository, page.source), 'utf8')).replace(BREAK, '')
  const title = html.match(/<h1.*<\/h1>\n/)[0], heading = page.written ? `<h1>${texts.licensesName}</h1>\n` : title
  const contents = headings.length < 5 ? '' : `<nav class="contents" aria-labelledby="contents"><p id="contents">${texts.contents}</p><ul>${headings.map(h => `<li><a href="#${h.id}">${h.html}</a></li>`).join('')}</ul></nav>\n`
  const article = `<article${page.written ? ` lang="${page.written}"` : ''}>\n${html.replace(title, '')}</article>`
  const other = page.lang === 'en' ? 'ja' : 'en', url = SITE + page.at
  const alternates = page.written || PAGES.some(p => p.at === page.other && p.written)
    ? [`<link rel="canonical" href="${SITE}licenses/">`]
    : [`<link rel="canonical" href="${url}">`, `<link rel="alternate" hreflang="${page.lang}" href="${url}">`, `<link rel="alternate" hreflang="${other}" href="${SITE}${page.other}">`, `<link rel="alternate" hreflang="x-default" href="${SITE}guide/">`]
  const values = {
    ...texts, ...page, kind, url, site: SITE, links: alternates.join('\n'), root: relative(page.at, ''), home: relative(page.at, texts.home), other: relative(page.at, page.other), otherLang: other,
    guide: relative(page.at, `${texts.home}guide/`), licenses: relative(page.at, `${texts.home}licenses/`), body: `${heading}${page.before ?? ''}${contents}${article}`,
  }
  const text = fs.readFileSync(path.join(import.meta.dirname, 'page.html'), 'utf8').replace(/\{\{(\w+)\}\}/g, (_, name) => values[name])
  fs.mkdirSync(path.join(out, page.at), { recursive: true })
  fs.writeFileSync(path.join(out, page.at, 'index.html'), text)
}

/** Every link within the site has to lead to a file, and to a heading if it names one. */
function check() {
  const files = fs.readdirSync(out, { recursive: true }).filter(f => f.endsWith('.html'))
  const pages = new Map(files.map(f => [path.join(out, f), fs.readFileSync(path.join(out, f), 'utf8')]))
  const problems = []
  for (const [file, html] of pages) {
    const ids = [...html.matchAll(/\sid="([^"]*)"/g)].map(m => m[1])
    ids.filter((id, i) => ids.indexOf(id) < i).forEach(id => problems.push(`${path.relative(out, file)}: two places are called ${id}`))
    const links = [...html.matchAll(/\s(?:href|src|srcset)="([^"]*)"|\scontent="(https:[^"]*)"/g)].map(m => m[1] ?? m[2])
    for (const link of links) {
      const here = link.startsWith(SITE)
      if (!here && /^[a-z]+:/i.test(link)) continue
      const [name, hash] = (here ? link.slice(SITE.length) : link).split('#')
      let found = here ? path.join(out, name) : name ? path.resolve(path.dirname(file), name) : file
      if (fs.statSync(found, { throwIfNoEntry: false })?.isDirectory()) found = path.join(found, 'index.html')
      if (!found.startsWith(out) || !fs.existsSync(found)) problems.push(`${path.relative(out, file)}: ${link}`)
      else if (hash && !pages.get(found)?.includes(`id="${decodeURIComponent(hash)}"`)) problems.push(`${path.relative(out, file)}: ${link} has no such heading`)
    }
  }
  if (problems.length) throw new Error(`the pages have problems\n${problems.join('\n')}`)
}

/** Lists the pages for search engines, each by the address that it gives as its own. */
function sitemap() {
  const files = fs.readdirSync(out, { recursive: true }).filter(f => f.endsWith('.html'))
  const urls = files.map(f => fs.readFileSync(path.join(out, f), 'utf8').match(/<link rel="canonical" href="([^"]*)">/)[1])
  const list = [...new Set(urls)].sort().map(url => `<url><loc>${url}</loc></url>`)
  fs.writeFileSync(path.join(out, 'sitemap.xml'), `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${list.join('\n')}\n</urlset>\n`)
}

fs.rmSync(out, { recursive: true, force: true })
fs.cpSync(path.join(repository, 'site'), out, { recursive: true })
PAGES.forEach(render)
check()
sitemap()
console.log(`${path.relative(process.cwd(), out)} is ready`)
