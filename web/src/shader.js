// Animated sky gradient rendered with the shaders.com engine (WebGPU): a MeshGradient run
// through a Pixelate filter so it matches the pixel-art scene drawn on top of it.
// Progressive enhancement: browsers without WebGPU (or with Save-Data) keep the CSS gradient.

const SKIES = {
  // 黃昏:sky blue → lavender → pink → apricot → golden glow at the horizon
  light: [
    { color: '#8ec9f2', position: 0 },
    { color: '#c7a6ec', position: 0.28 },
    { color: '#f29bc0', position: 0.55 },
    { color: '#ffb38a', position: 0.78 },
    { color: '#ffe08a', position: 1 },
  ],
  // 夜晚:ink → indigo → violet nebula → deep navy
  dark: [
    { color: '#04071a', position: 0 },
    { color: '#0f1846', position: 0.3 },
    { color: '#2a1f66', position: 0.58 },
    { color: '#3d2c7d', position: 0.78 },
    { color: '#0a0f2a', position: 1 },
  ],
}

function skyProps(prefs) {
  return {
    stops: SKIES[prefs.theme === 'dark' ? 'dark' : 'light'],
    speed: prefs.reduceMotion ? 0 : 0.22,
    count: 5,
    swirl: 0.25,
    drift: 0.35,
    seed: 7,
  }
}

function pixelScale() {
  // ~1 shader cell per 8 CSS px along the long edge
  return Math.max(48, Math.min(240, Math.round(Math.max(innerWidth, innerHeight) / 8)))
}

export function startShader(canvas, url, prefs) {
  if (!canvas || !('gpu' in navigator)) return
  if (navigator.connection && navigator.connection.saveData) return
  let started = false

  async function go() {
    if (started) return
    started = true
    cleanup()
    try {
      const mod = await import(/* webpackIgnore: true */ url)
      if (!mod.isWebGPUSupported()) return
      const adapter = await navigator.gpu.requestAdapter()
      if (!adapter) return
      const shader = await mod.createShader(
        canvas,
        {
          components: [
            { type: 'Pixelate', id: 'px', props: { scale: pixelScale() }, children: [{ type: 'MeshGradient', id: 'sky', props: skyProps(prefs) }] },
          ],
        },
        {
          disableTelemetry: true,
          onError: () => canvas.classList.remove('is-ready'),
        },
      )
      requestAnimationFrame(() => canvas.classList.add('is-ready'))
      prefs.on((p) => {
        try { shader.update('sky', skyProps(p)) } catch { /* ignore */ }
      })
      let t
      window.addEventListener('resize', () => {
        clearTimeout(t)
        t = setTimeout(() => { try { shader.update('px', { scale: pixelScale() }) } catch { /* ignore */ } }, 200)
      })
    } catch (err) {
      canvas.classList.remove('is-ready')
      console.info('[sky] shader unavailable, using CSS gradient', err && err.message)
    }
  }

  // Start on the first sign of a human (pointer move, touch, key, scroll) so the ~250 KB engine never
  // competes with first paint; fall back to an idle callback well after load.
  const events = ['pointermove', 'pointerdown', 'keydown', 'wheel', 'touchstart', 'scroll']
  const opts = { once: true, passive: true }
  const kick = () => setTimeout(go, 150)
  function cleanup() { events.forEach((e) => window.removeEventListener(e, kick, opts)) }
  const idle = window.requestIdleCallback || ((fn) => setTimeout(fn, 1))
  const onLoad = () => {
    events.forEach((e) => window.addEventListener(e, kick, opts))
    setTimeout(() => idle(go, { timeout: 5000 }), 12000)
  }
  if (document.readyState === 'complete') onLoad()
  else window.addEventListener('load', onLoad, { once: true })
}
