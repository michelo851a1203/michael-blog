// 蘋果章魚 MichaelHo 的技術手記 — client behaviour (progressive enhancement; the site works without JS).
import { startScene } from './scene.js'
import { startShader } from './shader.js'

const root = document.documentElement
const $ = (sel, el = document) => el.querySelector(sel)
const $$ = (sel, el = document) => Array.from(el.querySelectorAll(sel))
const darkMQ = window.matchMedia('(prefers-color-scheme: dark)')
const reduceMQ = window.matchMedia('(prefers-reduced-motion: reduce)')

const store = {
  get(k, d) { try { return localStorage.getItem(k) || d } catch { return d } },
  set(k, v) { try { localStorage.setItem(k, v) } catch { /* private mode */ } },
}

// --- screen-reader announcements ---------------------------------------------------------------
let announceTimer
function announce(msg) {
  const el = $('#announcer')
  if (!el) return
  el.textContent = ''
  clearTimeout(announceTimer)
  // A short delay makes VoiceOver reliably pick up repeated / quick messages.
  announceTimer = setTimeout(() => { el.textContent = msg }, 120)
}

// --- preferences: theme / font size / motion ---------------------------------------------------
const listeners = new Set()
export const prefs = {
  get theme() { return root.dataset.theme },
  get reduceMotion() { return root.dataset.motion === 'reduce' || reduceMQ.matches },
  on(fn) { listeners.add(fn) },
}
const emit = () => listeners.forEach((fn) => fn(prefs))

function applyTheme(pref) {
  const dark = pref === 'dark' || (pref === 'system' && darkMQ.matches)
  root.dataset.themePref = pref
  root.dataset.theme = dark ? 'dark' : 'light'
  emit()
}
function applyFont(size) { root.dataset.font = size; emit() }
function applyMotion(m) {
  if (m === 'reduce') root.dataset.motion = 'reduce'
  else delete root.dataset.motion
  emit()
}

const LABELS = {
  theme: { light: '已切換為黃昏海景(淺色)模式', dark: '已切換為星空夜晚(深色)模式', system: '已設定為跟隨系統配色' },
  font: { m: '文字大小:標準', l: '文字大小:大', xl: '文字大小:特大' },
  motion: { auto: '已開啟動態效果', reduce: '已減少動態效果' },
}

function syncSettingsForm() {
  const values = { theme: root.dataset.themePref || 'system', font: root.dataset.font || 'm', motion: root.dataset.motion === 'reduce' ? 'reduce' : 'auto' }
  for (const [name, value] of Object.entries(values)) {
    const input = $(`.settings input[name="${name}"][value="${value}"]`)
    if (input) input.checked = true
  }
}

function initSettings() {
  const details = $('#settings')
  if (!details) return
  syncSettingsForm()
  details.addEventListener('change', (e) => {
    const t = e.target
    if (!(t instanceof HTMLInputElement)) return
    store.set(t.name, t.value)
    if (t.name === 'theme') applyTheme(t.value)
    if (t.name === 'font') applyFont(t.value)
    if (t.name === 'motion') applyMotion(t.value)
    announce(LABELS[t.name]?.[t.value] || '')
  })
  // Close with Escape (focus returns to the toggle) or when clicking/tabbing outside.
  details.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && details.open) {
      details.open = false
      $('summary', details).focus()
    }
  })
  document.addEventListener('click', (e) => { if (details.open && !details.contains(e.target)) details.open = false })
  document.addEventListener('focusin', (e) => { if (details.open && !details.contains(e.target)) details.open = false })
  darkMQ.addEventListener('change', () => { if ((root.dataset.themePref || 'system') === 'system') applyTheme('system') })
  reduceMQ.addEventListener('change', emit)
}

// --- copy buttons on code blocks ---------------------------------------------------------------
async function copyText(text) {
  if (navigator.clipboard && window.isSecureContext) return navigator.clipboard.writeText(text)
  const ta = document.createElement('textarea')
  ta.value = text
  ta.setAttribute('readonly', '')
  ta.style.position = 'fixed'
  ta.style.opacity = '0'
  document.body.appendChild(ta)
  ta.select()
  document.execCommand('copy')
  ta.remove()
}
function initCopy() {
  document.addEventListener('click', async (e) => {
    const btn = e.target instanceof Element && e.target.closest('[data-copy]')
    if (!btn) return
    const code = btn.closest('.code-block')?.querySelector('code')
    if (!code) return
    const label = $('.copy-label', btn)
    try {
      await copyText(code.innerText.replace(/\n$/, ''))
      btn.classList.add('is-copied')
      if (label) label.textContent = '已複製'
      announce('已複製程式碼到剪貼簿')
    } catch {
      announce('複製失敗,請手動選取程式碼')
    }
    setTimeout(() => {
      btn.classList.remove('is-copied')
      if (label) label.textContent = '複製'
    }, 2000)
  })
}

// --- table of contents: highlight current section ----------------------------------------------
let tocObserver
function initToc(scope = document) {
  tocObserver?.disconnect()
  const toc = $('.toc', scope)
  if (!toc) return
  if (window.matchMedia('(max-width: 74.99em)').matches && $$('.toc li', toc).length > 6) $('details', toc)?.removeAttribute('open')
  const links = new Map($$('a[href^="#"]', toc).map((a) => [decodeURIComponent(a.getAttribute('href').slice(1)), a]))
  const headings = $$('.prose :is(h2,h3)[id]').filter((h) => links.has(h.id))
  let ticking = false
  let activeId = null
  const update = () => {
    ticking = false
    const line = innerHeight * 0.3
    let current = headings[0]
    for (const h of headings) {
      if (h.getBoundingClientRect().top <= line) current = h
      else break
    }
    if (!current || current.id === activeId) return
    activeId = current.id
    links.forEach((a, id) => {
      const on = id === activeId
      a.classList.toggle('is-active', on)
      if (on) a.setAttribute('aria-current', 'location')
      else a.removeAttribute('aria-current')
    })
  }
  const onScroll = () => {
    if (!ticking) {
      ticking = true
      requestAnimationFrame(update)
    }
  }
  window.addEventListener('scroll', onScroll, { passive: true })
  tocObserver = { disconnect: () => window.removeEventListener('scroll', onScroll) }
  update()
}

// --- AdSense: two gates, both required -----------------------------------------------------------
//  1. the reader has interacted (scroll / wheel / pointer / key / touch), so adsbygoogle.js (~100 KB of
//     third-party JS plus cookies) never competes with first paint, LCP or TBT — even when a slot is in
//     the first viewport, like the desktop sidebar slot next to the ToC;
//  2. a slot is within ~1 screen of the viewport, so slots the reader never reaches cost nothing.
// No timer fallback on purpose: a timer that fires during a lab run costs Lighthouse points.
const AD_EVENTS = ['scroll', 'wheel', 'pointermove', 'pointerdown', 'keydown', 'touchstart']
const AD_EVENT_OPTS = { passive: true, capture: true }
const nearAdSlots = new Set()
let adsArmed = false
let adsLoading = false
let adObserver

function loadAdScript(client) {
  if (adsLoading) return
  adsLoading = true
  const s = document.createElement('script')
  s.async = true
  s.crossOrigin = 'anonymous'
  s.src = `https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js?client=${encodeURIComponent(client)}`
  document.head.appendChild(s)
}

function flushAds() {
  if (!adsArmed) return
  for (const slot of nearAdSlots) {
    nearAdSlots.delete(slot)
    adObserver.unobserve(slot)
    // A boosted htmx navigation may have swapped the slot out before we got here.
    if (!slot.isConnected || slot.hasAttribute('data-ad-init')) continue
    slot.setAttribute('data-ad-init', '')
    loadAdScript(slot.dataset.adClient)
    try { (window.adsbygoogle = window.adsbygoogle || []).push({}) } catch { /* blocked */ }
  }
}

function armAds() {
  if (adsArmed) return
  adsArmed = true
  AD_EVENTS.forEach((e) => window.removeEventListener(e, armAds, AD_EVENT_OPTS))
  flushAds()
}

function initAds(scope = document) {
  const slots = $$('ins.adsbygoogle:not([data-ad-init])', scope)
  if (!slots.length) return
  if (!adObserver) {
    adObserver = new IntersectionObserver((entries) => {
      for (const en of entries) {
        if (en.isIntersecting) nearAdSlots.add(en.target)
        else nearAdSlots.delete(en.target)
      }
      flushAds()
    }, { rootMargin: '100% 0px' })
    if (!adsArmed) AD_EVENTS.forEach((e) => window.addEventListener(e, armAds, AD_EVENT_OPTS))
  }
  slots.forEach((s) => adObserver.observe(s))
}

// --- htmx integration: focus management & announcements for boosted navigation ----------------
function afterNavigate() {
  const main = $('#main')
  if (!main) return
  const heading = $('h1', main)
  const title = main.dataset.title || document.title
  // Move focus to the new page's <h1> so keyboard & screen-reader users start at the content.
  if (heading) {
    if (!heading.hasAttribute('tabindex')) heading.setAttribute('tabindex', '-1')
    heading.focus({ preventScroll: true })
  } else {
    main.focus({ preventScroll: true })
  }
  if (!location.hash) window.scrollTo({ top: 0, behavior: 'instant' })
  announce(`已載入頁面:${title.split('|')[0]}`)
  initToc(main)
  initAds(main)
}

function initHtmx() {
  let currentMain = $('#main')
  const onNavigated = () => {
    const main = $('#main')
    if (main && main !== currentMain) {
      currentMain = main
      afterNavigate()
      return true
    }
    return false
  }
  document.body.addEventListener('htmx:historyRestore', onNavigated)
  // Entrance animation for the new page (see [data-enter] in styles.css). afterSwap runs in the same
  // task as the DOM swap, so the new <main> never paints before the animation starts. It is a data
  // attribute because htmx rewrites `class` on same-id elements when it settles.
  document.body.addEventListener('htmx:afterSwap', () => {
    const main = $('#main')
    if (main && main !== currentMain) main.dataset.enter = ''
  })
  document.body.addEventListener('htmx:afterSettle', (e) => {
    // #main is swapped with outerHTML on boosted navigation, so a new element means a new page.
    if (onNavigated()) return
    const target = e.detail.target
    if (target && target.id === 'post-list') {
      const list = $('#post-list')
      const n = list ? Number(list.dataset.count || 0) : 0
      const q = $('#q')?.value.trim()
      announce(q ? (n ? `找到 ${n} 篇符合「${q}」的文章` : `找不到符合「${q}」的文章`) : `顯示 ${n} 篇文章`)
    }
  })
  // "Load more": focus the first newly added card so keyboard users continue from there.
  document.body.addEventListener('htmx:beforeSwap', (e) => {
    if (e.detail.target?.id === 'post-items') e.detail.target.dataset.before = String(e.detail.target.children.length)
  })
  document.body.addEventListener('htmx:afterSwap', (e) => {
    const t = e.detail.target
    if (t?.id !== 'post-items') return
    const first = t.children[Number(t.dataset.before || 0)]
    const link = first && $('.post-card-title a', first)
    if (link) {
      link.focus()
      announce(`已載入更多文章,共顯示 ${t.children.length} 篇`)
    } else {
      announce('沒有更多文章了')
    }
  })
  document.body.addEventListener('htmx:responseError', () => announce('載入失敗,請稍後再試'))
  document.body.addEventListener('htmx:sendError', () => announce('網路連線失敗,請檢查網路後再試'))
  // When the search box is cleared, show the full list again.
  document.addEventListener('search', (e) => { if (e.target?.id === 'q' && !e.target.value) window.htmx?.trigger(e.target.form, 'submit') }, true)
}

// --- boot ---------------------------------------------------------------------------------------
function boot() {
  initSettings()
  initCopy()
  initHtmx()
  initToc()
  initAds()
  const scene = startScene($('#sky-scene'), prefs)
  // The WebGPU shader (shaders.com engine) is heavy, so it is fetched only after the page is idle.
  const shaderUrl = $('script[data-shaders]')?.dataset.shaders
  if (shaderUrl) startShader($('#sky-shader'), shaderUrl, prefs, scene)
}

if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot)
else boot()
