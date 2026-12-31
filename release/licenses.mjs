// Collect the licences of the Rust libraries that are in the app for a system. MIT, BSD and others ask that their notice
// goes along with the app.
//
// node release/licenses.mjs <target> <file>
//
// It fails if a library has no text or a licence that is not in KINDS, so that somebody looks at it. A tool like
// cargo-about puts the standard text there, with "<copyright holders>" in it, and says nothing.
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'

const release = import.meta.dirname, repository = path.dirname(release), [target, output] = process.argv.slice(2)
if (!output) throw new Error('usage: node release/licenses.mjs <target> <file>')

/** What may be in the app, and how the text of each is recognized. If there is a choice, the first is taken. */
const BSD = 'Redistribution and use in source and binary forms', NAMES = /neither the names?|may not be used to endorse/i
const KINDS = {
  'MIT': text => text.includes('Permission is hereby granted, free of charge'),
  'BSD-2-Clause': text => text.includes(BSD) && !NAMES.test(text),
  'BSD-3-Clause': text => text.includes(BSD) && NAMES.test(text),
  'ISC': text => text.includes('Permission to use, copy, modify, and/or distribute this software for any purpose with or without fee is hereby granted, provided'),
  'Zlib': text => /This software is provided ['‘]as-is['’], without any express or implied/i.test(text),
  'Apache-2.0': text => /Apache License,? Version 2\.0/i.test(text),
  'Unicode-3.0': text => /Unicode License V3/i.test(text),
  'CC0-1.0': text => /CC0 1\.0 Universal/i.test(text),
  'CDLA-Permissive-2.0': text => /Community Data License Agreement - Permissive - Version 2\.0/i.test(text),
  'MPL-2.0': text => /Mozilla Public License,? Version 2\.0/i.test(text),
}
const flat = text => text.replace(/\s+/g, ' ').trim()
const cargo = args => execFileSync('cargo', args, { cwd: repository, encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'inherit'] })

/** The ways to follow an SPDX expression, each a list of licences. */
function ways(expression) {
  const words = expression.replaceAll('/', ' OR ').match(/[()]|[^\s()]+/g)
  const single = () => {
    if (words[0] === '(') { words.shift(); const inner = either(); words.shift(); return inner }
    let name = words.shift()
    if (words[0] === 'WITH') name += ` ${words.shift()} ${words.shift()}`
    return [[name]]
  }
  const all = () => {
    let found = single()
    while (words[0] === 'AND') { words.shift(); const next = single(); found = found.flatMap(a => next.map(b => [...a, ...b])) }
    return found
  }
  const either = () => {
    const found = all()
    while (words[0] === 'OR') { words.shift(); found.push(...all()) }
    return found
  }
  return either()
}

/** Texts that the authors have in their repository but not in the library, by the name of the library. */
const kept = new Map()
for (const file of fs.readdirSync(path.join(release, 'licenses'))) {
  const [, names, text] = fs.readFileSync(path.join(release, 'licenses', file), 'utf8').match(/^For: (.*)\n(?:From: .*\n)?\n([^]*)$/)
  names.split(' ').forEach(name => kept.set(name, text))
}

function texts(folder) {
  const folders = [folder, ...['LICENSES', 'licenses', 'license'].map(f => path.join(folder, f)).filter(f => fs.statSync(f, { throwIfNoEntry: false })?.isDirectory())]
  const files = new Set(folders.flatMap(f => fs.readdirSync(f, { withFileTypes: true }).filter(e => e.isFile() && (f !== folder || /^(un)?licen[cs]e|^copying|^copyright|^notice|third.?party/i.test(e.name))).map(e => fs.realpathSync(path.join(f, e.name)))))
  return [...files].sort().map(f => ({ name: path.basename(f), text: fs.readFileSync(f, 'utf8').replace(/\r\n/g, '\n').trim() }))
}

// Without the libraries that only help to build it, and the macros, which run in the compiler.
const tree = cargo(['tree', '--locked', '-p', 'pianosh', '--target', target, '-e', 'normal,no-proc-macro', '--prefix', 'none', '-f', '{p}'])
const linked = new Set(tree.split('\n').filter(Boolean).map(line => line.split(' ').slice(0, 2).join(' ')))
const libraries = JSON.parse(cargo(['metadata', '--locked', '--format-version', '1', '--filter-platform', target])).packages
  .filter(p => p.source && linked.has(`${p.name} v${p.version}`)).sort((a, b) => a.name.localeCompare(b.name, 'en') || a.version.localeCompare(b.version, 'en'))

const problems = [], groups = new Map(), sources = []
const list = fs.readFileSync(path.join(repository, 'THIRD_PARTY_LICENSES.md'), 'utf8'), order = Object.keys(KINDS)
const add = (text, user) => { const key = flat(text), group = groups.get(key) ?? { text: text.trim(), users: [] }; group.users.push(user); groups.set(key, group) }
for (const { name, version, license, manifest_path } of libraries) {
  const own = texts(path.dirname(manifest_path)), all = kept.has(name) ? [...own, { name: '', text: kept.get(name) }] : own
  const possible = ways(license ?? 'none').filter(way => way.every(kind => kind in KINDS))
  if (!possible.length) { problems.push(`${name} ${version}: the licence ${license} is not one of those that may be in the app`); continue }
  const found = possible.sort((a, b) => Math.max(...a.map(k => order.indexOf(k))) - Math.max(...b.map(k => order.indexOf(k)))).find(way => way.every(kind => all.some(({ text }) => KINDS[kind](flat(text)))))
  if (!found) { problems.push(`${name} ${version}: there is no text for ${license}. Put the one of its authors into release/licenses`); continue }
  const chosen = new Set()
  // Its own text goes before the kept one, which may be of another version.
  for (const kind of found) { const fitting = own.filter(({ text }) => KINDS[kind](flat(text))); (fitting.length ? fitting : all.filter(({ text }) => KINDS[kind](flat(text)))).forEach(t => chosen.add(t)) }
  // Notices that belong to no licence in particular, such as those that Apache 2.0 asks for.
  own.filter(t => /^notice|^copyright|third.?party/i.test(t.name)).forEach(t => chosen.add(t))
  for (const { text } of chosen) {
    if (/<(year|copyright holders?|owner)>/i.test(text)) problems.push(`${name} ${version}: its text is a form that nobody filled in`)
    add(text, `${name} ${version} (${found.join(' and ')})`)
  }
  if (found.includes('MPL-2.0')) {
    sources.push(`${name} ${version}: https://static.crates.io/crates/${name}/${name}-${version}.crate`)
    if (!list.includes(`\`${name}\``)) problems.push(`${name}: THIRD_PARTY_LICENSES.md has to name each library under MPL 2.0`)
  }
}
const compiler = cargo(['--version']).split(' ')[1]
add(kept.get('std'), `Rust standard library ${compiler} (MIT)`)
if (problems.length) {
  problems.forEach(p => console.error(`::error::${p}`))
  process.exit(1)
}

const line = '='.repeat(80)
fs.mkdirSync(path.dirname(output), { recursive: true })
fs.writeFileSync(output, `Licenses of the ${libraries.length} Rust libraries in pianosh for ${target}

Each text is here once, below the libraries it is for. Where a library may be used under one of
several licenses, the one named here is used. Each library is at https://crates.io/crates/<name>.

The source code of the libraries under the Mozilla Public License 2.0, which are used unchanged:
${sources.map(s => `  ${s}`).join('\n')}

${[...groups.values()].map(({ text, users }) => `${line}\n${users.join('\n')}\n${line}\n\n${text}\n`).join('\n')}`)
console.log(`${output}: ${libraries.length} libraries, ${groups.size} texts`)
