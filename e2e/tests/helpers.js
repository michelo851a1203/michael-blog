export const PAGES = ['/', '/posts/hello-rust-lambda-blog', '/posts/htmx-accessibility', '/tags', '/tags/aws', '/about', '/support', '/search?q=rust', '/missing-page']

export async function setPrefs(page, { theme = 'light', font = 'm', motion = 'reduce' } = {}) {
  await page.addInitScript(([t, f, m]) => {
    localStorage.setItem('theme', t)
    localStorage.setItem('font', f)
    localStorage.setItem('motion', m)
  }, [theme, font, motion])
}

/** Elements that stick out past the viewport (causing horizontal scroll). */
export async function overflowReport(page) {
  return page.evaluate(() => {
    const vw = document.documentElement.clientWidth
    const bad = []
    for (const el of document.querySelectorAll('body *')) {
      if (el.closest('.sky, pre, .table-wrap, .visually-hidden, .skip-link')) continue
      if (el.closest('details:not([open]) > :not(summary)')) continue
      const r = el.getBoundingClientRect()
      if (r.width && (r.right > vw + 1 || r.left < -1)) bad.push(`${el.tagName.toLowerCase()}.${[...el.classList].join('.')} [${Math.round(r.left)}, ${Math.round(r.right)}] > ${vw}`)
    }
    return { scroll: document.documentElement.scrollWidth - vw, bad: bad.slice(0, 5) }
  })
}
