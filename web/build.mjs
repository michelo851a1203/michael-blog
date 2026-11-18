// Front-end asset pipeline.
//   node build.mjs        -> writes minified + precompressed assets into ../static
//
// Outputs (all embedded into the Rust binary at compile time by build.rs):
//   styles.css            inlined into every page (critical CSS, no render-blocking request)
//   app.js                site behaviour: settings, a11y focus management, pixel scene, ads, copy buttons
//   htmx.min.js           vendored htmx 2 (self-hosted: no third-party request, CSP friendly)
//   shaders.js            shaders.com (MIT engine) trimmed to the components we use, lazy-loaded
import * as esbuild from 'esbuild'
import fs from 'node:fs'
import path from 'node:path'
import zlib from 'node:zlib'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const out = path.resolve(here, '../static')
fs.mkdirSync(out, { recursive: true })

// --- shaders.com: replace the 200-component registry by the few we use --------------------------
const SHADER_COMPONENTS = ['MeshGradient', 'Pixelate']
const core = path.resolve(here, 'node_modules/shaders/dist/core')
const coreFiles = fs.readdirSync(core)
const registryStub = SHADER_COMPONENTS.map((name, i) => {
  const file = coreFiles.find((f) => f.startsWith(name + '-') && f.endsWith('.js'))
  if (!file) throw new Error(`shaders component ${name} not found`)
  return `import { n as d${i} } from ${JSON.stringify(path.join(core, file))};`
}).join('\n') + `
const defs = [${SHADER_COMPONENTS.map((_, i) => 'd' + i).join(', ')}];
export function getAllShaders() { return defs.map((d) => ({ name: d.name, definition: d })); }
`
const slimRegistry = {
  name: 'slim-shaders-registry',
  setup(b) {
    b.onResolve({ filter: /core\/registry\.js$/ }, () => ({ path: 'slim-registry', namespace: 'slim' }))
    b.onLoad({ filter: /.*/, namespace: 'slim' }, () => ({ contents: registryStub, resolveDir: core, loader: 'js' }))
  },
}

const common = { bundle: true, minify: true, legalComments: 'none', target: ['es2020', 'safari15', 'firefox115', 'chrome100'] }

await esbuild.build({
  ...common,
  entryPoints: [path.join(here, 'src/shaders-entry.js')],
  format: 'esm',
  outfile: path.join(out, 'shaders.js'),
  plugins: [slimRegistry],
})

// typegpu (a shaders.com dependency) probes for eval support with `new Function("return true")`.
// Our CSP forbids eval, so the probe would log a CSP violation; take the built-in no-eval path.
{
  const file = path.join(out, 'shaders.js')
  const src = fs.readFileSync(file, 'utf8')
  const probe = 'new Function("return true"),!0'
  if (!src.includes(probe)) throw new Error('typegpu eval probe not found — check shaders upgrade')
  fs.writeFileSync(file, src.replace(probe, '!1'))
}

await esbuild.build({
  ...common,
  entryPoints: [path.join(here, 'src/app.js')],
  format: 'iife',
  outfile: path.join(out, 'app.js'),
})

await esbuild.build({
  ...common,
  entryPoints: [path.join(here, 'src/styles.css')],
  loader: { '.css': 'css' },
  outfile: path.join(out, 'styles.css'),
})

// The tiny pre-paint script (theme + font size) is inlined into <head>; Rust hashes it for the CSP.
const head = await esbuild.transform(fs.readFileSync(path.join(here, 'src/head.js'), 'utf8'), {
  minify: true,
  target: 'es2018',
})
fs.writeFileSync(path.join(out, 'head.js'), head.code.trim())

fs.copyFileSync(path.join(here, 'node_modules/htmx.org/dist/htmx.min.js'), path.join(out, 'htmx.min.js'))

// --- precompress text assets that are served as files ------------------------------------------
for (const name of ['app.js', 'htmx.min.js', 'shaders.js']) {
  const buf = fs.readFileSync(path.join(out, name))
  fs.writeFileSync(
    path.join(out, name + '.br'),
    zlib.brotliCompressSync(buf, {
      params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 11, [zlib.constants.BROTLI_PARAM_SIZE_HINT]: buf.length },
    }),
  )
  fs.writeFileSync(path.join(out, name + '.gz'), zlib.gzipSync(buf, { level: 9 }))
}

for (const f of fs.readdirSync(out).sort()) {
  console.log(f.padEnd(24), fs.statSync(path.join(out, f)).size.toLocaleString().padStart(10), 'B')
}
