// What the app says, from locales/*.json. `core/tests/texts.rs` finds what is missing there.
export const LOCALES = { ko: '한국어', en: 'English', ja: '日本語' }
export const locale = localStorage.getItem('locale') ?? Object.keys(LOCALES).find(l => navigator.language.startsWith(l)) ?? 'en'
const texts = await (await fetch(`locales/${locale}.json`)).json()

export const t = (key, values = {}) => (texts[key] ?? key).replace(/\{(\w+)\}/g, (_, name) => values[name])
export const isKnown = key => key in texts
/** What Rust sends, or an error of the browser. */
export const told = message => message?.key ? t(message.key, { detail: message.detail == null ? '' : told(message.detail) }) : String(message?.message ?? message)

document.documentElement.lang = locale
document.querySelectorAll('[data-text]').forEach(e => { e.textContent = t(e.dataset.text) })
document.querySelectorAll('[data-title]').forEach(e => { e.title = e.ariaLabel = t(e.dataset.title) })
