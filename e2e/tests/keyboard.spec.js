// Keyboard & screen-reader behaviour: skip link, settings, htmx navigation focus, live announcements.
import { test, expect } from '@playwright/test'
import { setPrefs } from './helpers.js'

test.skip(({ isMobile }) => isMobile, 'keyboard flows are for devices with a keyboard')

const tabKey = (browserName) => (browserName === 'webkit' ? 'Alt+Tab' : 'Tab') // Safari: Option+Tab reaches links

test('first Tab reaches the skip link, which moves focus to main', async ({ page, browserName }) => {
  await setPrefs(page)
  await page.goto('/')
  await page.keyboard.press(tabKey(browserName))
  await expect(page.locator('.skip-link')).toBeFocused()
  await expect(page.locator('.skip-link')).toBeInViewport()
  await page.keyboard.press('Enter')
  await expect(page).toHaveURL(/#main$/)
})

test('tab order follows the visual order and every stop is visible', async ({ page, browserName }) => {
  await setPrefs(page)
  await page.goto('/')
  const seen = []
  for (let i = 0; i < 14; i++) {
    await page.keyboard.press(tabKey(browserName))
    const info = await page.evaluate(() => {
      const el = document.activeElement
      const r = el.getBoundingClientRect()
      const cs = getComputedStyle(el)
      return { label: (el.getAttribute('aria-label') || el.textContent || el.value || '').trim().slice(0, 20), w: r.width, h: r.height, outline: cs.outlineStyle !== 'none' || cs.boxShadow !== 'none' }
    })
    expect(info.w * info.h, `focus stop ${i} (${info.label}) is visible`).toBeGreaterThan(0)
    seen.push(info.label)
  }
  expect(seen[0]).toBe('跳到主要內容')
  expect(seen.slice(1, 3).join('|')).toContain('蘋果章魚')
  expect(seen).toContain('文章')
  expect(seen).toContain('顯示設定:配色與字級')
})

test('settings: keyboard opens panel, arrows change theme, Escape closes and restores focus', async ({ page }) => {
  await setPrefs(page, { theme: 'light' })
  await page.goto('/')
  await expect(page.locator('#settings input[name="theme"][value="light"]')).toBeChecked() // app.js booted
  const summary = page.locator('summary.settings-toggle')
  await summary.focus()
  await page.keyboard.press('Enter')
  await expect(page.locator('#settings')).toHaveAttribute('open', '')
  await page.locator('input[name="theme"][value="light"]').focus()
  await page.keyboard.press('ArrowRight')
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark')
  await expect(page.locator('#announcer')).toHaveText(/星空夜晚/)
  await page.locator('input[name="font"][value="m"]').focus()
  await page.keyboard.press('ArrowRight')
  await expect(page.locator('html')).toHaveAttribute('data-font', 'l')
  await page.keyboard.press('Escape')
  await expect(page.locator('#settings')).not.toHaveAttribute('open', '')
  await expect(summary).toBeFocused()
  // persisted across reloads, applied before paint
  // (a fresh tab in the same profile, without the test's init script)
  const fresh = await page.context().newPage()
  await fresh.goto('/about')
  await expect(fresh.locator('html')).toHaveAttribute('data-theme', 'dark')
  await expect(fresh.locator('html')).toHaveAttribute('data-font', 'l')
})

test('htmx boosted navigation moves focus to the new h1 and announces the page', async ({ page }) => {
  await setPrefs(page)
  await page.goto('/')
  await page.locator('.post-card-title a').first().click()
  await expect(page).toHaveURL(/\/posts\//)
  await expect(page.locator('h1.post-title')).toBeFocused()
  await expect(page.locator('#announcer')).toHaveText(/已載入頁面/)
  await expect(page).toHaveTitle(/蘋果章魚 MichaelHo 的技術手記/)
  // back button restores the list
  await page.goBack()
  await expect(page.locator('.post-card').first()).toBeVisible()
  // nav aria-current is updated out-of-band
  await page.locator('#primary-nav a[href="/tags"]').click()
  await expect(page.locator('#primary-nav a[href="/tags"]')).toHaveAttribute('aria-current', 'page')
  await expect(page.locator('h1')).toBeFocused()
})

test('boosted navigation fades the new page in with a CSS animation, not a view transition', async ({ page }) => {
  await page.goto('/about')
  const main = page.locator('#main')
  await expect(main).not.toHaveAttribute('data-enter') // the initial load is never animated (LCP)
  await page.locator('#primary-nav a[href="/"]').click()
  await expect(page.locator('.hero-card')).toBeVisible()
  await expect(main).toHaveAttribute('data-enter', '')
  await expect.poll(() => main.evaluate((el) => el.getAnimations().length)).toBe(0)
  const end = await main.evaluate((el) => {
    const s = getComputedStyle(el)
    return [s.opacity, s.transform, s.viewTransitionName ?? 'none', el.getBoundingClientRect().left]
  })
  expect(end).toEqual(['1', 'none', 'none', 0])
})

test('live search filters the list and announces the result count', async ({ page }) => {
  await setPrefs(page)
  await page.goto('/')
  await page.locator('#q').fill('VoiceOver')
  await expect(page.locator('.post-card')).toHaveCount(1)
  await expect(page.locator('#announcer')).toHaveText(/找到 1 篇/)
  await page.locator('#q').fill('完全不存在的字')
  await expect(page.locator('.post-card')).toHaveCount(0)
  await expect(page.locator('#announcer')).toHaveText(/找不到/)
})

test('code copy button copies and announces', async ({ page, context, browserName }) => {
  if (browserName === 'chromium') await context.grantPermissions(['clipboard-read', 'clipboard-write'])
  await setPrefs(page)
  await page.goto('/posts/hello-rust-lambda-blog')
  const btn = page.locator('.copy-btn').first()
  await btn.focus()
  await page.keyboard.press('Enter')
  await expect(page.locator('#announcer')).toHaveText(/已複製|複製失敗/)
  if (browserName === 'chromium') {
    expect(await page.evaluate(() => navigator.clipboard.readText())).toContain('pub async fn catalog')
  }
})

test('code blocks and tables are keyboard scrollable', async ({ page }) => {
  await setPrefs(page)
  await page.goto('/posts/hello-rust-lambda-blog')
  for (const sel of ['.code-block pre', '.table-wrap']) {
    await expect(page.locator(sel).first()).toHaveAttribute('tabindex', '0')
  }
})

test('works without JavaScript', async ({ browser }) => {
  const ctx = await browser.newContext({ javaScriptEnabled: false })
  const page = await ctx.newPage()
  await page.goto('/')
  await page.locator('.post-card-title a').first().click()
  await expect(page.locator('h1.post-title')).toBeVisible()
  await page.goto('/search?q=rust')
  await expect(page.locator('.post-card').first()).toBeVisible()
  await ctx.close()
})
