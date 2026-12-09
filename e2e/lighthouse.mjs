// Runs Lighthouse (mobile + desktop) on key pages and fails if any category is below 100.
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'

const base = process.env.BASE_URL || 'http://localhost:3000'
const pages = ['/', '/posts/hello-rust-lambda-blog', '/tags', '/about', '/support', '/tags/aws']
fs.mkdirSync('lighthouse-reports', { recursive: true })
let failed = false
for (const path of pages) {
  for (const preset of ['mobile', 'desktop']) {
    const out = `lighthouse-reports/${preset}${path.replace(/\W+/g, '_')}.json`
    const args = [`${base}${path}`, '--quiet', '--chrome-flags=--headless=new', '--output=json', `--output-path=${out}`]
    if (preset === 'desktop') args.push('--preset=desktop')
    execFileSync('npx', ['lighthouse', ...args], { stdio: 'ignore' })
    const r = JSON.parse(fs.readFileSync(out, 'utf8'))
    const scores = Object.fromEntries(Object.entries(r.categories).map(([k, v]) => [k, Math.round(v.score * 100)]))
    const ok = Object.values(scores).every((s) => s === 100)
    failed ||= !ok
    console.log(`${ok ? '✓' : '✗'} ${preset.padEnd(7)} ${path.padEnd(32)}`, scores)
  }
}
process.exit(failed ? 1 : 0)
