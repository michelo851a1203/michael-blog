// Runs synchronously in <head> before first paint: applies saved theme, font size and motion
// preference so there is no flash of the wrong theme and no layout shift when prefs load.
(function () {
  var d = document.documentElement, t = 'system', f = 'm', m = 'auto'
  try {
    t = localStorage.getItem('theme') || 'system'
    f = localStorage.getItem('font') || 'm'
    m = localStorage.getItem('motion') || 'auto'
  } catch (e) {}
  var dark = t === 'dark' || (t === 'system' && window.matchMedia('(prefers-color-scheme: dark)').matches)
  d.setAttribute('data-theme', dark ? 'dark' : 'light')
  d.setAttribute('data-theme-pref', t)
  d.setAttribute('data-font', /^(m|l|xl)$/.test(f) ? f : 'm')
  if (m === 'reduce') d.setAttribute('data-motion', 'reduce')
  d.classList.add('js')
})()
