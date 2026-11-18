// RWD: no horizontal scrolling / overflowing elements at any width, theme or font size.
import { test, expect } from '@playwright/test'
import { PAGES, setPrefs, overflowReport } from './helpers.js'

const WIDTHS = [320, 375, 430, 768, 834, 1024, 1280, 1440, 1920, 2560]

for (const font of ['m', 'l', 'xl']) {
  for (const theme of ['light', 'dark']) {
    test(`no horizontal overflow · ${theme} · font ${font}`, async ({ page }, info) => {
      test.skip(!info.project.name.endsWith('desktop'), 'width sweep runs on desktop engines')
      await setPrefs(page, { theme, font })
      for (const path of PAGES) {
        for (const width of WIDTHS) {
          await page.setViewportSize({ width, height: 900 })
          await page.goto(path)
          const r = await overflowReport(page)
          expect.soft(r, `${path} @ ${width}px`).toEqual({ scroll: 0, bad: [] })
        }
      }
    })
  }
}

test('device viewport renders without overflow and with readable text size', async ({ page }) => {
  await setPrefs(page, { theme: 'light', font: 'm' })
  for (const path of PAGES) {
    await page.goto(path)
    expect(await overflowReport(page), path).toEqual({ scroll: 0, bad: [] })
    const size = await page.evaluate(() => parseFloat(getComputedStyle(document.querySelector('main p') || document.body).fontSize))
    expect(size, `${path} body text ≥ 16px`).toBeGreaterThanOrEqual(15.5)
  }
})

test('font size levels scale text', async ({ page }) => {
  const sizes = {}
  for (const font of ['m', 'l', 'xl']) {
    await setPrefs(page, { font })
    await page.goto('/posts/hello-rust-lambda-blog')
    sizes[font] = await page.evaluate(() => parseFloat(getComputedStyle(document.querySelector('.prose p')).fontSize))
  }
  expect(sizes.l).toBeGreaterThan(sizes.m * 1.15)
  expect(sizes.xl).toBeGreaterThan(sizes.m * 1.3)
})

test('screenshots for visual review', async ({ page }, info) => {
  for (const theme of ['light', 'dark']) {
    await setPrefs(page, { theme, font: 'm' })
    for (const [name, path] of [['home', '/'], ['post', '/posts/hello-rust-lambda-blog']]) {
      await page.goto(path)
      await page.waitForTimeout(300)
      await page.screenshot({ path: `screenshots/${info.project.name}-${name}-${theme}.png` })
    }
  }
})
