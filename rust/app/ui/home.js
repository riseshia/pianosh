const { invoke } = window.__TAURI__.core
const $ = id => document.getElementById(id)
const element = (tag, props = {}, ...children) => { const e = Object.assign(document.createElement(tag), props); e.append(...children); return e }
const complain = e => { $('error').textContent = e ? told(String(e.message ?? e)) : ''; $('error').hidden = !e }
const ask = text => window.__TAURI__.dialog.ask(text, { title: 'scoregen', kind: 'warning' })

// Asked once for what the user has just done. Whoever declines finds a button beside the song.
const mayAsk = () => localStorage.setItem('ask', 'yes')
const agreement = () => { $('agreement').returnValue = ''; $('agreement').showModal() }
$('agreement').onclose = () => { if ($('agreement').returnValue) act('agree_to_download') }
$('agreement').querySelectorAll('a').forEach(a => { a.onclick = e => { e.preventDefault(); window.__TAURI__.opener.openUrl(a.href).catch(complain) } })

async function take(paths) {
  complain()
  mayAsk()
  const problems = []
  for (const path of paths) {
    try { await invoke('add_song', { path, vocal: $('vocal').checked }) } catch (e) { problems.push(`${path.split(/[\\/]/).pop()}: ${told(String(e))}`) }
  }
  if (problems.length) complain(problems.join('\n'))
  await refresh()
}
$('drop').onclick = async () => {
  const picked = await window.__TAURI__.dialog.open({ multiple: true, filters: [{ name: t('노래'), extensions: ['mp3', 'wav', 'flac', 'm4a', 'ogg'] }] })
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
  $('download').hidden = !await invoke('incomplete')
  const busy = songs.some(s => s.state === 'waiting' || s.state === 'working')
  const now = JSON.stringify(songs.map(s => ({ ...s, minutes: minutes(s) })))
  // Redrawing an unchanged list would take the keyboard focus away.
  if (now !== drawn) { drawn = now; draw(songs) }
  if (songs.some(s => s.state === 'unagreed') && localStorage.getItem('ask') && !$('agreement').open) {
    localStorage.removeItem('ask')
    agreement()
  }
  if (busy) timer = setTimeout(() => refresh().catch(complain), 1000)
}
const minutes = s => s.since ? Math.floor((Date.now() / 1000 - s.since) / 60) : 0
const kinds = { piano: '피아노 연주', instrumental: '연주곡', band: '보컬 있는 곡' }
const act = (command, args) => invoke(command, args).then(refresh).catch(complain)
function draw(songs) {
  $('songs').replaceChildren(...songs.map(s => {
    const about = s.kind ? `${t(kinds[s.kind])}${s.kind === 'band' && !s.vocal ? ` ${t('(보컬 뺌)')}` : ''} · ${t(s.kind === 'piano' ? '그대로 받아 적음' : '피아노 악보로 편곡')}` : t('새 곡')
    const line = { ready: about, waiting: `${about} · ${t('앞 곡이 끝나기를 기다리는 중')}`, working: `${told(s.step ?? '')}…${minutes(s) ? ` ${t('({n}분째)', { n: minutes(s) })}` : ''}`, unagreed: t('이 곡을 들으려면 모델을 한 번 받아야 해요 (2.8GB)'), failed: t('분석하지 못했어요: {e}', { e: told(s.error ?? '') }) }[s.state]
    const row = element('div', { className: 'song' }, element('div', { className: 'what' }, element('b', { textContent: s.title }), element('span', { className: s.state === 'failed' ? 'bad small' : 'soft small', textContent: line })))
    if (s.state === 'ready') {
      const last = s.short && localStorage.getItem(`version:${s.id}`) || 'full'
      row.append(element('a', { className: 'button main', href: `editor.html?id=${s.id}&version=${last}`, textContent: t('열기') }))
      const again = async (kind, vocal, question) => {
        const sure = await ask(`${question}\n${t('이 곡의 편곡은 모두 지워져요.')}`)
        if (sure) { mayAsk(); await act('analyse_as', { id: s.id, kind, vocal }) }
        return sure
      }
      const select = element('select', { ariaLabel: t('{title}의 종류', s), title: t('자동으로 알아낸 종류예요. 틀렸을 때만 바꾸세요.'), onchange: async () => { if (!await again(select.value, s.vocal, t('{kind}(으)로 다시 분석할까요?', { kind: t(kinds[select.value]) }))) select.value = s.kind } })
      Object.entries(kinds).forEach(([kind, name]) => select.append(element('option', { value: kind, textContent: t(name), selected: kind === s.kind })))
      row.querySelector('.what span').append(` · ${t('종류')} `, select)
      if (s.kind !== 'piano') row.append(element('button', { textContent: t('다시 편곡'), title: t('앱이 새로워졌을 때, 들은 내용은 그대로 두고 피아노 악보만 새로 만들어요.'), onclick: () => again(s.kind, s.vocal, t('피아노 악보를 새로 만들까요?')) }))
      if (s.kind === 'band') row.append(element('button', { textContent: t(s.vocal ? '보컬 빼기' : '보컬 넣기'), onclick: () => again(s.kind, !s.vocal, t(s.vocal ? '보컬을 빼고 다시 분석할까요?' : '보컬을 넣어서 다시 분석할까요?')) }))
    }
    if (s.state === 'unagreed') row.append(element('button', { className: 'main', textContent: t('모델 받기'), onclick: agreement }))
    if (s.state === 'failed') row.append(element('button', { textContent: t('다시 하기'), onclick: () => act('retry', { id: s.id }) }))
    if (s.state !== 'working') row.append(element('button', { textContent: t('삭제'), ariaLabel: t('{title} 삭제', s), onclick: async () => await ask(`${t("'{title}'을(를) 목록에서 지울까요?", s)}\n${t('고른 내용도 같이 지워져요. 저장한 악보와 원래 음원 파일은 그대로 남아요.')}`) && act('remove_song', { id: s.id }) }))
    return row
  }))
  if (!songs.length) $('songs').append(element('p', { className: 'song soft', textContent: t('아직 곡이 없어요. 위에 노래 파일을 넣어 보세요.') }))
}
refresh().catch(complain)
