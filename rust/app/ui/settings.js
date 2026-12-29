const { invoke } = window.__TAURI__.core
const $ = id => document.getElementById(id)
const say = (id, text) => { $(id).textContent = text; $(id).hidden = !text }
const complain = e => say('error', e ? told(String(e.message ?? e)) : '')

Object.entries(LOCALES).forEach(([value, name]) => $('locale').append(new Option(name, value, false, value === locale)))
$('locale').onchange = () => { localStorage.setItem('locale', $('locale').value); location.reload() }
const REACHES = { 9: '6도 (도–라)', 11: '7도 (도–시)', 12: '8도, 한 옥타브 (도–도)', 14: '9도 (도–레)', 16: '10도 (도–미)' }
Object.entries(REACHES).forEach(([value, name]) => $('reach').append(new Option(t(name), value)))
invoke('reach').then(reach => { $('reach').value = reach }).catch(complain)
$('reach').onchange = () => { complain(); invoke('set_reach', { reach: +$('reach').value }).catch(complain) }
$('arranger').value = localStorage.getItem('arranger') ?? ''
$('arranger').oninput = () => localStorage.setItem('arranger', $('arranger').value.trim())

async function show() {
  const { bytes, complete } = await invoke('model'), size = (bytes / 1e9).toFixed(1)
  $('model').textContent = complete ? t('받아 뒀어요 ({size}GB)', { size }) : bytes ? t('받다가 말았어요 ({size}GB / 2.8GB)', { size }) : t('아직 안 받았어요')
  $('delete').disabled = !bytes
}
$('folder').onclick = () => { complain(); invoke('open_model_folder').catch(complain) }
$('delete').onclick = async () => {
  complain(); say('done', '')
  if (!await window.__TAURI__.dialog.ask(`${t('모델을 지울까요?')}\n${t('다시 쓰려면 2.8GB를 또 받아야 해요.')}`, { title: 'scoregen', kind: 'warning' })) return
  await invoke('delete_model').then(() => say('done', t('모델을 지웠어요.'))).catch(complain)
  await show()
}
show().catch(complain)
