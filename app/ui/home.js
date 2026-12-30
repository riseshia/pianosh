import { t, told } from './text.js'

const { invoke } = window.__TAURI__.core
const $ = id => document.getElementById(id)
const element = (tag, props = {}, ...children) => { const e = Object.assign(document.createElement(tag), props); e.append(...children); return e }
const complain = e => { $('error').textContent = e ? told(e) : ''; $('error').hidden = !e }
const ask = text => window.__TAURI__.dialog.ask(text, { title: 'pianosh', kind: 'warning' })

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
    try { await invoke('add_song', { path, vocal: $('vocal').checked }) } catch (e) { problems.push(`${path.split(/[\\/]/).pop()}: ${told(e)}`) }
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

let timer, drawn
async function refresh() {
  clearTimeout(timer)
  const songs = await invoke('songs')
  const { left } = await invoke('model')
  $('download').textContent = t('home.download', { size: gigabytes(left) })
  $('download').hidden = !left
  const busy = songs.some(s => s.state === 'waiting' || s.state === 'working')
  const now = JSON.stringify(songs.map(s => ({ ...s, minutes: minutes(s) })))
  // Redrawing an unchanged list would take the keyboard focus away.
  if (now !== drawn) { drawn = now; draw(songs) }
  if (songs.some(s => s.state === 'unagreed') && localStorage.getItem('ask') && !$('agreement').open) {
    localStorage.removeItem('ask')
    await agreement()
  }
  if (busy) timer = setTimeout(() => refresh().catch(complain), 1000)
}
const minutes = s => s.since ? Math.floor((Date.now() / 1000 - s.since) / 60) : 0
const kinds = { piano: 'kind.piano', instrumental: 'kind.instrumental', band: 'kind.band' }
const act = (command, args) => invoke(command, args).then(refresh).catch(complain)
function draw(songs) {
  $('songs').replaceChildren(...songs.map(s => {
    const about = s.kind ? `${t(kinds[s.kind])}${s.kind === 'band' && !s.vocal ? ` ${t('song.without-vocal')}` : ''} · ${t(s.kind === 'piano' ? 'song.transcribed' : 'song.arranged')}` : t('song.new')
    const line = { ready: about, waiting: `${about} · ${t('song.waiting')}`, working: s.task?.stopping ? t('song.cancelling') : `${told(s.step)}…${minutes(s) ? ` ${t('song.minutes', { n: minutes(s) })}` : ''}${s.task?.fell_back ? ` · ${t('song.on-processor')}` : ''}`, cancelled: `${about} · ${t('song.cancelled')}`, unagreed: t('song.needs-model'), failed: t('song.failed', { detail: told(s.error) }) }[s.state]
    const row = element('div', { className: 'song' }, element('div', { className: 'what' }, element('b', { textContent: s.title }), element('span', { className: s.state === 'failed' ? 'bad small' : 'soft small', textContent: line })))
    if (s.state === 'ready') {
      const last = s.short && localStorage.getItem(`version:${s.id}`) || 'full'
      row.append(element('a', { className: 'button main', href: `editor.html?id=${s.id}&version=${last}`, textContent: t('song.open') }))
      const again = async (kind, vocal, question) => {
        const sure = await ask(`${question}\n${t('song.arrangements-lost')}`)
        if (sure) { mayAsk(); await act('analyse_as', { id: s.id, kind, vocal }) }
        return sure
      }
      const select = element('select', { ariaLabel: t('song.kind-of', s), title: t('song.kind-about'), onchange: async () => { if (!await again(select.value, s.vocal, t('song.ask-kind', { kind: t(kinds[select.value]) }))) select.value = s.kind } })
      Object.entries(kinds).forEach(([kind, name]) => select.append(element('option', { value: kind, textContent: t(name), selected: kind === s.kind })))
      row.querySelector('.what span').append(` · ${t('song.kind')} `, select)
      if (s.kind !== 'piano') row.append(element('button', { textContent: t('song.again'), title: t('song.again-about'), onclick: () => again(s.kind, s.vocal, t('song.ask-again')) }))
      if (s.kind === 'band') row.append(element('button', { textContent: t(s.vocal ? 'song.drop-vocal' : 'song.add-vocal'), onclick: () => again(s.kind, !s.vocal, t(s.vocal ? 'song.ask-drop-vocal' : 'song.ask-add-vocal')) }))
    }
    if (s.state === 'unagreed') row.append(element('button', { className: 'main', textContent: t('song.get-model'), onclick: () => agreement().catch(complain) }))
    if (s.state === 'failed') row.append(element('button', { textContent: t('song.retry'), onclick: () => act('retry', { id: s.id }) }))
    if (s.state === 'cancelled') row.append(element('button', { className: 'main', textContent: t('song.start'), onclick: () => { mayAsk(); act('retry', { id: s.id }) } }))
    if (s.state === 'waiting' || s.state === 'working') row.append(element('button', { textContent: t('common.cancel'), ariaLabel: t('song.cancel-named', s), disabled: s.task?.stopping ?? false, onclick: () => act('cancel', { id: s.id }) }))
    row.append(element('button', { textContent: t('song.remove'), ariaLabel: t('song.remove-named', s), onclick: async () => await ask(`${t('song.ask-remove', s)}\n${t('song.remove-about')}`) && act('remove_song', { id: s.id }) }))
    return row
  }))
  if (!songs.length) $('songs').append(element('p', { className: 'song soft', textContent: t('home.empty') }))
}
refresh().catch(complain)
