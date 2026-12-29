import { LOCALES, locale, t, told } from './text.js'

const { invoke } = window.__TAURI__.core
const $ = id => document.getElementById(id)
const say = (id, text) => { $(id).textContent = text; $(id).hidden = !text }
const complain = e => say('error', e ? told(e) : '')

Object.entries(LOCALES).forEach(([value, name]) => $('locale').append(new Option(name, value, false, value === locale)))
$('locale').onchange = () => { localStorage.setItem('locale', $('locale').value); location.reload() }
invoke('hand').then(({ span }) => { $('span').value = span }).catch(complain)
$('span').onchange = () => { complain(); invoke('set_hand', { size: { span: $('span').valueAsNumber || 0 } }).catch(complain) }
$('arranger').value = localStorage.getItem('arranger') ?? ''
$('arranger').oninput = () => localStorage.setItem('arranger', $('arranger').value.trim())

async function show() {
  const { bytes, complete } = await invoke('model'), size = (bytes / 1e9).toFixed(1)
  $('model').textContent = complete ? t('model.complete', { size }) : bytes ? t('model.partial', { size }) : t('model.missing')
  $('delete').disabled = !bytes
}
$('folder').onclick = () => { complain(); invoke('open_model_folder').catch(complain) }
$('delete').onclick = async () => {
  complain(); say('done', '')
  if (!await window.__TAURI__.dialog.ask(`${t('model.ask-delete')}\n${t('model.delete-about')}`, { title: 'scoregen', kind: 'warning' })) return
  await invoke('delete_model').then(() => say('done', t('model.deleted'))).catch(complain)
  await show()
}
show().catch(complain)
