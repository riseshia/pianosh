import { t, told } from './text.js'

const { invoke } = window.__TAURI__.core
const $ = id => document.getElementById(id)
const element = (tag, props = {}, ...children) => { const e = Object.assign(document.createElement(tag), props); e.append(...children); return e }
const complain = e => { $('error').textContent = e ? told(e) : ''; $('error').hidden = !e; if (e) $('error').scrollIntoView({ block: 'nearest' }) }
const warn = text => window.__TAURI__.dialog.ask(text, { title: 'pianosh', kind: 'warning' })
/** Shows a dialog and waits for the value of the button that closes it, which is empty if it is left. */
function ask(id) {
  const dialog = $(id)
  dialog.returnValue = ''
  dialog.showModal()
  return new Promise(r => dialog.addEventListener('close', () => r(dialog.returnValue), { once: true }))
}
$('sure').querySelector('[type=button]').onclick = () => $('sure').close()

// Asked once for what the user has just done. Whoever declines finds a button beside the song.
const mayAsk = () => localStorage.setItem('ask', 'yes')
const gigabytes = bytes => (bytes / 1e9).toFixed(1)
const agreement = async () => { $('size').textContent = t('agreement.size', { size: gigabytes((await invoke('model')).left) }); $('agreement').returnValue = ''; $('agreement').showModal() }
$('agreement').onclose = () => { if ($('agreement').returnValue) act('agree_to_download') }
$('agreement').querySelectorAll('a').forEach(a => { a.onclick = e => { e.preventDefault(); window.__TAURI__.opener.openUrl(a.href).catch(complain) } })

async function take(paths) {
  complain()
  mayAsk()
  const problems = []
  for (const path of paths) {
    try { await invoke('add_song', { path, vocal: $('vocal').checked }); keepPage(1) } catch (e) { problems.push(`${path.split(/[\\/]/).pop()}: ${told(e)}`) }
  }
  if (problems.length) complain(problems.join('\n'))
  await refresh()
}
$('drop').onclick = async () => {
  const picked = await window.__TAURI__.dialog.open({ multiple: true, filters: [{ name: t('home.song-files'), extensions: ['mp3', 'wav', 'flac', 'm4a', 'ogg'] }] })
  if (picked) await take(picked)
}
window.__TAURI__.webview.getCurrentWebview().onDragDropEvent(({ payload }) => {
  $('drop').classList.toggle('over', payload.type === 'enter' || payload.type === 'over')
  if (payload.type === 'drop') take(payload.paths)
})

const PAGE = 20
let songs = [], page = Number(sessionStorage.getItem('page')) || 1
// Until the app is closed, for the user comes back from a song to where they left.
const keepPage = to => { page = to; sessionStorage.setItem('page', to) }

let timer, drawn
async function refresh() {
  clearTimeout(timer)
  songs = await invoke('songs')
  const { left } = await invoke('model')
  $('download').textContent = t('home.download', { size: gigabytes(left) })
  $('download').hidden = !left
  show()
  if (songs.some(s => s.state === 'unagreed') && localStorage.getItem('ask') && !$('agreement').open) {
    localStorage.removeItem('ask')
    await agreement()
  }
  if (songs.some(isUnderWay)) timer = setTimeout(() => refresh().catch(complain), 1000)
}
const isUnderWay = s => s.state === 'waiting' || s.state === 'working'
const canConvert = s => s.state === 'ready' && s.kind !== 'piano'
const say = (id, text) => { if ($(id).textContent !== text) $(id).textContent = text }

let chosen = new Set(), choosing = false
const onPage = () => songs.slice((page - 1) * PAGE, page * PAGE)
function show() {
  const pages = Math.max(1, Math.ceil(songs.length / PAGE)), left = songs.filter(isUnderWay).length
  if (page > pages) keepPage(pages)
  chosen = new Set(songs.map(s => s.id).filter(id => chosen.has(id)))
  if (!songs.length) choosing = false
  say('queue', left ? t('list.left', { n: left }) : '')
  $('choose').hidden = choosing || !songs.length
  $('bar').hidden = !choosing
  $('pages').hidden = pages < 2
  $('previous').disabled = page === 1
  $('next').disabled = page === pages
  const now = JSON.stringify([choosing, page, pages, onPage().map(s => ({ ...s, minutes: minutes(s) }))])
  // Redrawing an unchanged list would close a menu that is open.
  if (now !== drawn) { drawn = now; number(pages); draw(onPage()) }
  count()
}
function number(pages) {
  $('numbers').replaceChildren(...Array.from({ length: pages }, (_, i) => {
    const button = element('button', { textContent: i + 1, ariaLabel: t('list.page', { n: i + 1 }), onclick: () => turn(i + 1) })
    if (i + 1 === page) button.ariaCurrent = 'page'
    return button
  }))
}
function turn(to, pressed) {
  keepPage(to)
  show()
  const button = pressed && !pressed.disabled ? pressed : $('numbers').querySelector('[aria-current]')
  button.focus({ preventScroll: true })
  $('top').scrollIntoView()
}
$('pages').ariaLabel = t('list.pages')
$('previous').onclick = () => turn(page - 1, $('previous'))
$('next').onclick = () => turn(page + 1, $('next'))

function count() {
  const here = onPage().filter(s => chosen.has(s.id)).length
  $('whole').checked = here > 0 && here === onPage().length
  $('whole').indeterminate = here > 0 && here < onPage().length
  say('count', choosing ? t('list.chosen', { n: chosen.size }) : '')
  $('remove').disabled = $('again').disabled = !chosen.size
}
function choose(on) {
  choosing = on
  chosen.clear()
  show()
  $(on ? 'whole' : songs.length ? 'choose' : 'drop').focus()
}
$('bar').ariaLabel = t('list.choose')
$('choose').onclick = () => choose(true)
$('leave').onclick = () => choose(false)
$('whole').onchange = () => {
  onPage().forEach(s => chosen[$('whole').checked ? 'add' : 'delete'](s.id))
  $('songs').querySelectorAll('input').forEach(box => { box.checked = $('whole').checked })
  count()
}
async function isSure(title, about, yes) {
  $('sure-title').textContent = title
  $('sure-about').textContent = about
  $('sure-yes').textContent = yes
  return await ask('sure') === 'yes'
}
/** One after the other. Those with which it does not work stay chosen. */
async function withEach(list, work) {
  complain()
  $('bar').inert = $('songs').inert = true
  const problems = [], failed = []
  for (const s of list) {
    try { await work(s) } catch (e) { problems.push(`${s.title}: ${told(e)}`); failed.push(s.id) }
  }
  $('bar').inert = $('songs').inert = false
  if (problems.length) complain(problems.join('\n'))
  await refresh().catch(complain)
  choose(problems.length > 0)
  chosen = new Set(failed)
  $('songs').querySelectorAll('input').forEach(box => { box.checked = chosen.has(box.value) })
  count()
}
$('remove').onclick = async () => {
  // The one being analysed last. After it the next one that waits would begin, only to be stopped as well.
  const list = songs.filter(s => chosen.has(s.id)).sort((a, b) => (a.state === 'working') - (b.state === 'working'))
  if (await isSure(t('list.ask-remove', { n: list.length }), t('list.remove-about'), t('song.remove'))) await withEach(list, s => invoke('remove_song', { id: s.id }))
}
$('again').onclick = async () => {
  const list = songs.filter(s => chosen.has(s.id) && canConvert(s)), others = chosen.size - list.length
  if (!list.length) return complain(t('list.none-to-convert'))
  const about = [t('list.arrangements-lost'), ...others ? [t('list.passed-over', { n: others })] : []].join('\n')
  if (!await isSure(t('list.ask-again', { n: list.length }), about, t('song.again'))) return
  mayAsk()
  await withEach(list, s => invoke('analyse_as', { id: s.id, kind: s.kind, vocal: s.vocal }))
}

const minutes = s => s.since ? Math.floor((Date.now() / 1000 - s.since) / 60) : 0
const kinds = { piano: 'kind.piano', instrumental: 'kind.instrumental', band: 'kind.band' }
const act = (command, args) => invoke(command, args).then(refresh).catch(complain)
const controls = row => [...row?.querySelectorAll('a, button, select, input') ?? []]
function draw(songs) {
  const held = document.activeElement.closest('.song'), place = [...$('songs').children].indexOf(held), control = controls(held).indexOf(document.activeElement)
  const rows = songs.map(s => {
    const about = s.kind ? `${t(kinds[s.kind])}${s.kind === 'band' && !s.vocal ? ` ${t('song.without-vocal')}` : ''} · ${t(s.kind === 'piano' ? 'song.transcribed' : 'song.arranged')}` : t('song.new')
    const line = { ready: about, waiting: `${about} · ${t('song.waiting')}`, working: s.task?.stopping ? t('song.cancelling') : `${told(s.step)}…${minutes(s) ? ` ${t('song.minutes', { n: minutes(s) })}` : ''}${s.task?.fell_back ? ` · ${t('song.on-processor')}` : ''}`, cancelled: `${about} · ${t('song.cancelled')}`, unagreed: t('song.needs-model'), failed: t('song.failed', { detail: told(s.error) }) }[s.state]
    const what = element('div', { className: 'what' }, element('b', { textContent: s.title }), element('span', { className: s.state === 'failed' ? 'bad small' : 'soft small', textContent: line }))
    if (choosing) {
      const box = element('input', { type: 'checkbox', value: s.id, checked: chosen.has(s.id), onchange: () => { chosen[box.checked ? 'add' : 'delete'](s.id); count() } })
      return element('label', { className: 'song' }, box, what)
    }
    const row = element('div', { className: 'song' }, what)
    if (s.state === 'ready') {
      const last = s.short && localStorage.getItem(`version:${s.id}`) || 'full'
      row.append(element('a', { className: 'button main', href: `editor.html?id=${s.id}&version=${last}`, textContent: t('song.open') }))
      const again = async (kind, vocal, question) => {
        const sure = await warn(`${question}\n${t('song.arrangements-lost')}`)
        if (sure) { mayAsk(); await act('analyse_as', { id: s.id, kind, vocal }) }
        return sure
      }
      const select = element('select', { ariaLabel: t('song.kind-of', s), title: t('song.kind-about'), onchange: async () => { if (!await again(select.value, s.vocal, t('song.ask-kind', { kind: t(kinds[select.value]) }))) select.value = s.kind } })
      Object.entries(kinds).forEach(([kind, name]) => select.append(element('option', { value: kind, textContent: t(name), selected: kind === s.kind })))
      row.querySelector('.what span').append(` · ${t('song.kind')} `, select)
      if (canConvert(s)) row.append(element('button', { textContent: t('song.again'), title: t('song.again-about'), onclick: () => again(s.kind, s.vocal, t('song.ask-again')) }))
      if (s.kind === 'band') row.append(element('button', { textContent: t(s.vocal ? 'song.drop-vocal' : 'song.add-vocal'), onclick: () => again(s.kind, !s.vocal, t(s.vocal ? 'song.ask-drop-vocal' : 'song.ask-add-vocal')) }))
    }
    if (s.state === 'unagreed') row.append(element('button', { className: 'main', textContent: t('song.get-model'), onclick: () => agreement().catch(complain) }))
    if (s.state === 'failed') row.append(element('button', { textContent: t('song.retry'), onclick: () => act('retry', { id: s.id }) }))
    if (s.state === 'cancelled') row.append(element('button', { className: 'main', textContent: t('song.start'), onclick: () => { mayAsk(); act('retry', { id: s.id }) } }))
    if (isUnderWay(s)) row.append(element('button', { textContent: t('common.cancel'), ariaLabel: t('song.cancel-named', s), disabled: s.task?.stopping ?? false, onclick: () => act('cancel', { id: s.id }) }))
    row.append(element('button', { textContent: t('song.remove'), ariaLabel: t('song.remove-named', s), onclick: async () => await warn(`${t('song.ask-remove', s)}\n${t('song.remove-about')}`) && act('remove_song', { id: s.id }) }))
    return row
  })
  rows.forEach((row, i) => { row.dataset.id = songs[i].id })
  $('songs').replaceChildren(...rows)
  if (!songs.length) $('songs').append(element('p', { className: 'song soft', textContent: t('home.empty') }))
  if (!held) return
  // The keyboard stays with the song, or goes to the one in its place if it was deleted.
  const same = rows.find(row => row.dataset.id === held.dataset.id)
  const all = controls(same ?? rows[Math.min(place, rows.length - 1)])
  ;(all[same ? Math.min(control, all.length - 1) : all.length - 1] ?? $('drop')).focus({ preventScroll: true })
}
refresh().catch(complain)
