import { LOCALES, locale, t, told } from './text.js'

const { invoke } = window.__TAURI__.core
const $ = id => document.getElementById(id)
const say = (id, text) => { $(id).textContent = text; $(id).hidden = !text }
const complain = e => say('error', e ? told(e) : '')

Object.entries(LOCALES).forEach(([value, name]) => $('locale').append(new Option(name, value, false, value === locale)))
$('locale').onchange = () => { localStorage.setItem('locale', $('locale').value); location.reload() }
invoke('hand').then(({ span }) => { $('span').value = span }).catch(complain)
$('span').onchange = () => { complain(); invoke('set_hand', { size: { span: $('span').valueAsNumber || 0 } }).catch(complain) }
const extras = document.querySelectorAll('[data-extra]')
invoke('extras').then(shown => extras.forEach(box => { box.checked = shown[box.dataset.extra] })).catch(complain)
extras.forEach(box => { box.onchange = () => { complain(); invoke('show_extra', { extra: box.dataset.extra, shown: box.checked }).catch(complain) } })

// macOS tries a library in several places and names them all with their folders. The first says why, and the folders can
// tell who the user is.
const shorten = text => text.replace(/\), '.*/s, ')').replace(/(^|[\s'"(])\/[^'",()]*\//g, '$1')

invoke('device').then(({ card, reason, fell_back }) => {
  $('device').textContent = reason ? t('device.cpu') : card ? t('device.card', { name: card }) : t('device.unnamed-card')
  $('slow').hidden = !reason
  say('reason', reason ? shorten(told(reason)) : fell_back ? t('device.fell-back') : '')
}).catch(complain)

const gigabytes = bytes => (bytes / 1e9).toFixed(1)
let all
async function show() {
  const { done, left, ready } = await invoke('model'), size = gigabytes(done)
  all = gigabytes(done + left)
  $('model').textContent = ready ? t('model.complete', { size }) : done ? t('model.partial', { size, all }) : t('model.missing')
  $('delete').disabled = !done
}
$('folder').onclick = () => { complain(); invoke('open_model_folder').catch(complain) }
$('delete').onclick = async () => {
  complain(); say('done', '')
  if (!await window.__TAURI__.dialog.ask(`${t('model.ask-delete')}\n${t('model.delete-about', { all })}`, { title: 'pianosh', kind: 'warning' })) return
  await invoke('delete_model').then(() => say('done', t('model.deleted'))).catch(complain)
  await show()
}
show().catch(complain)

let newer
invoke('app_version').then(({ number, looks }) => { $('version').textContent = t('update.in-use', { version: number }); $('looks').checked = looks }).catch(complain)
$('looks').onchange = () => { say('found', ''); invoke('set_update_looks', { on: $('looks').checked }).catch(e => say('found', told(e))) }
$('look').onclick = async () => {
  $('look').disabled = true
  say('found', t('update.looking'))
  try {
    newer = await invoke('look_for_update')
    say('found', newer ? t('update.news', { version: newer }) : t('update.none'))
  } catch (e) { newer = null; say('found', told(e)) }
  $('open-update').hidden = !newer
  $('look').disabled = false
}
$('open-update').onclick = () => invoke('open_update_page', { number: newer }).catch(e => say('found', told(e)))
