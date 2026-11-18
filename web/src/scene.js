// Pixel-art scene drawn on a tiny canvas (1 scene pixel = 3–4 CSS px) and upscaled with
// `image-rendering: pixelated`.
//   light → 黃昏:the sun sitting on the horizon, shimmering reflection, clouds, gulls
//   dark  → 夜晚:twinkling stars, a crescent moon, shooting stars, moonlit waves, lighthouse beam
// Animation runs at ~12 fps (a deliberate retro cadence that is also cheap on battery), pauses in
// background tabs and renders a single still frame when the user prefers reduced motion.

function rng(seed) {
  return function () {
    seed |= 0
    seed = (seed + 0x6d2b79f5) | 0
    let t = Math.imul(seed ^ (seed >>> 15), 1 | seed)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

const PALETTE = {
  light: {
    sea: ['#f7b8c6', '#e8a6c9', '#c9a2d9', '#a49ade', '#8590d8', '#6d80cf', '#5a6fc4', '#4b5fb5', '#40529f'],
    horizon: '#fff0c9',
    sunTop: '#ffe9a3', sunMid: '#ffc566', sunLow: '#ff9a5c',
    halo: ['rgba(255,226,150,0.38)', 'rgba(255,214,150,0.22)', 'rgba(255,200,160,0.12)'],
    glint: ['#fff2bf', '#ffd36b'],
    sparkle: 'rgba(255,255,255,0.8)',
    cloud: '#fff4f7', cloudShade: '#f6c2d4',
    land: '#6b4677', landDark: '#553763', tower: '#fff4f0', stripe: '#d9415f', lamp: '#ffd36b',
    bird: '#5a3d6e',
  },
  dark: {
    sea: ['#2c3672', '#232c62', '#1d2554', '#182048', '#141b3e', '#111735', '#0e132d', '#0b1026', '#080c1f'],
    horizon: '#3a4590',
    moon: '#fdf6d3', moonShade: '#e2d6a2', crater: '#d8cb93',
    halo: ['rgba(253,246,211,0.16)', 'rgba(200,200,255,0.09)', 'rgba(160,160,255,0.05)'],
    glint: ['#fdf6d3', '#bdb6a0'],
    sparkle: 'rgba(200,214,255,0.65)',
    stars: ['#ffffff', '#fdf6d3', '#c9d4ff', '#ffd9ec'],
    cloud: 'rgba(60,66,130,0.55)', cloudShade: 'rgba(35,40,90,0.55)',
    land: '#0a0e24', landDark: '#05081a', tower: '#1b2147', stripe: '#3b2350', lamp: '#ffe9a0',
    bird: null,
  },
}

export function startScene(canvas, prefs) {
  if (!canvas || !canvas.getContext) return null
  const ctx = canvas.getContext('2d')
  if (!ctx) return null
  let W = 0, H = 0, horizon = 0, stars = [], clouds = [], sparkles = [], lastW = 0, lastH = 0
  let raf = 0, lastFrame = 0, running = false, theme = prefs.theme
  const start = performance.now()

  function layout() {
    const el = canvas.parentElement
    const vw = el.clientWidth || innerWidth
    const vh = el.clientHeight || innerHeight
    // Ignore small height changes (mobile URL bar showing/hiding) to avoid the horizon jumping.
    if (vw === lastW && Math.abs(vh - lastH) < 140 && W) return false
    lastW = vw; lastH = vh
    const px = vw < 600 ? 3 : 4
    W = Math.max(80, Math.ceil(vw / px))
    H = Math.max(60, Math.ceil(vh / px))
    canvas.width = W
    canvas.height = H
    horizon = Math.round(H * (vw < vh ? 0.76 : 0.7))
    const r = rng(20261118)
    stars = Array.from({ length: Math.floor((W * horizon) / 150) }, () => ({
      x: Math.floor(r() * W), y: Math.floor(r() * (horizon - 6)),
      big: r() < 0.06, c: Math.floor(r() * 4), sp: 0.6 + r() * 2.2, ph: r() * 6.28,
    }))
    clouds = Array.from({ length: Math.max(3, Math.round(W / 110)) }, (_, i) => ({
      x: r() * W, y: Math.floor(H * (0.12 + r() * 0.36)), w: 14 + Math.floor(r() * 22), sp: 0.6 + r() * 1.2, seed: i,
    }))
    sparkles = Array.from({ length: Math.floor(W / 4) }, () => ({
      x: Math.floor(r() * W), y: horizon + 2 + Math.floor(r() * (H - horizon - 2)), len: 2 + Math.floor(r() * 4), sp: 0.5 + r() * 1.5, ph: r() * 6.28,
    }))
    return true
  }

  const rect = (x, y, w, h, c) => { ctx.fillStyle = c; ctx.fillRect(Math.round(x), Math.round(y), Math.round(w), Math.round(h)) }

  function disc(cx, cy, R, color, clipY = Infinity) {
    ctx.fillStyle = color
    for (let dy = -R; dy <= R; dy++) {
      const y = cy + dy
      if (y >= clipY) break
      const hw = Math.floor(Math.sqrt(R * R - dy * dy))
      ctx.fillRect(Math.round(cx - hw), Math.round(y), hw * 2 + 1, 1)
    }
  }

  function drawSun(p, t) {
    const sx = Math.round(W * (lastW >= 1280 ? 0.9 : W < 200 ? 0.66 : 0.72))
    const R = Math.round(Math.min(48, Math.max(11, Math.min(W, H) * 0.12)))
    const pulse = Math.round(Math.sin(t * 0.8))
    disc(sx, horizon, R + 14 + pulse, p.halo[2], horizon)
    disc(sx, horizon, R + 8, p.halo[1], horizon)
    disc(sx, horizon, R + 3, p.halo[0], horizon)
    for (let dy = -R; dy < 0; dy++) {
      const k = -dy / R // 1 at top → 0 at horizon
      // retro "sunset stripes": gaps that thicken towards the horizon
      if (k < 0.5) {
        const band = Math.floor((0.5 - k) * 10)
        if ((-dy + Math.floor(t * 3)) % 5 < Math.min(band, 3) && band > 0) continue
      }
      const hw = Math.floor(Math.sqrt(R * R - dy * dy))
      rect(sx - hw, horizon + dy, hw * 2 + 1, 1, k > 0.62 ? p.sunTop : k > 0.3 ? p.sunMid : p.sunLow)
    }
    return { x: sx, R }
  }

  function drawMoon(p, t) {
    const portrait = H > W
    const mx = Math.round(W * (lastW >= 1280 ? 0.9 : 0.76)), my = Math.round(H * (portrait ? 0.15 : 0.2))
    const R = Math.round(Math.min(30, Math.max(8, Math.min(W, H) * 0.075)))
    disc(mx, my, R + 12, p.halo[2])
    disc(mx, my, R + 6, p.halo[1])
    disc(mx, my, R + 2, p.halo[0])
    // crescent = disc A minus disc B (shifted towards the upper right)
    const bx = mx + R * 0.48, by = my - R * 0.22, RB = R * 0.9
    for (let dy = -R; dy <= R; dy++) {
      const hw = Math.floor(Math.sqrt(R * R - dy * dy))
      for (let dx = -hw; dx <= hw; dx++) {
        const x = mx + dx, y = my + dy
        const ex = x - bx, ey = y - by
        if (ex * ex + ey * ey < RB * RB) continue
        const edge = dx < -hw + 2 || dy > R - 2
        rect(x, y, 1, 1, edge ? p.moonShade : p.moon)
      }
    }
    for (const [cx, cy] of [[-0.55, 0.15], [-0.3, 0.55], [-0.7, -0.3]]) {
      rect(mx + Math.round(cx * R), my + Math.round(cy * R), 2, 1, p.crater)
    }
    return { x: mx, R }
  }

  function drawStars(p, t) {
    for (const s of stars) {
      const b = 0.5 + 0.5 * Math.sin(t * s.sp + s.ph)
      if (b < 0.2) continue
      ctx.globalAlpha = 0.35 + 0.65 * b
      const c = p.stars[s.c]
      rect(s.x, s.y, 1, 1, c)
      if (s.big && b > 0.7) {
        rect(s.x - 1, s.y, 3, 1, c)
        rect(s.x, s.y - 1, 1, 3, c)
      }
    }
    ctx.globalAlpha = 1
    // shooting star every ~9 s
    const cycle = t % 9
    if (cycle < 0.9) {
      const k = cycle / 0.9
      const x0 = W * 0.15 + k * W * 0.35, y0 = H * 0.08 + k * H * 0.16
      for (let i = 0; i < 12; i++) {
        ctx.globalAlpha = (1 - i / 12) * (1 - k * 0.6)
        rect(x0 - i * 2, y0 - i, 2, 1, '#ffffff')
      }
      ctx.globalAlpha = 1
    }
  }

  function drawClouds(p, t, dark) {
    for (const c of clouds) {
      if (dark && c.seed % 2) continue
      const x = ((c.x + t * c.sp) % (W + c.w * 2)) - c.w
      const w = c.w, y = c.y
      rect(x + w * 0.2, y - 3, w * 0.35, 3, p.cloud)
      rect(x + w * 0.45, y - 5, w * 0.3, 5, p.cloud)
      rect(x, y, w, 3, p.cloud)
      rect(x + 2, y + 3, w - 4, 1, p.cloudShade)
    }
  }

  function drawBirds(p, t) {
    if (!p.bird) return
    for (let i = 0; i < 3; i++) {
      const x = ((t * (3 + i) + i * 47) % (W + 40)) - 20
      const y = Math.round(H * (0.22 + i * 0.05) + Math.sin(t * 1.3 + i) * 2)
      const up = Math.floor(t * 4 + i) % 2 === 0
      rect(x, y, 1, 1, p.bird); rect(x + 4, y, 1, 1, p.bird)
      rect(x + 1, y + (up ? -1 : 1), 1, 1, p.bird); rect(x + 3, y + (up ? -1 : 1), 1, 1, p.bird)
      rect(x + 2, y, 1, 1, p.bird)
    }
  }

  function drawSea(p, t, src) {
    const depth = H - horizon
    for (let y = horizon; y < H; y++) {
      const k = (y - horizon) / depth
      rect(0, y, W, 1, p.sea[Math.min(p.sea.length - 1, Math.floor(Math.pow(k, 0.75) * p.sea.length))])
    }
    rect(0, horizon, W, 1, p.horizon)
    // reflection column under the sun / moon
    for (let d = 1; d < depth; d++) {
      const k = d / depth
      const wob = Math.sin(t * 2.2 + d * 0.9)
      if ((d + Math.floor(t * 5)) % 3 === 0) continue
      const w = Math.max(1, src.R * (1.15 - k * 0.85) * (0.7 + 0.3 * wob))
      const off = Math.round(Math.sin(t * 1.6 + d * 1.7) * (1 + k * 3))
      ctx.globalAlpha = 0.95 - k * 0.55
      rect(src.x - w + off, horizon + d, w * 2, 1, p.glint[d % 2])
    }
    ctx.globalAlpha = 1
    for (const s of sparkles) {
      const b = Math.sin(t * s.sp + s.ph)
      if (b < 0.55) continue
      rect(s.x + Math.round(Math.sin(t * 0.7 + s.ph) * 2), s.y, s.len, 1, p.sparkle)
    }
  }

  function drawIsland(p, t, dark) {
    const ix = Math.round(W * (W < 200 ? 0.04 : 0.08))
    const base = horizon
    // hill
    for (let i = 0; i < 6; i++) rect(ix - i * 2, base - 6 + i, 34 + i * 4, 1, i < 2 ? p.land : p.landDark)
    // palm tree
    const px = ix + 24
    for (let i = 0; i < 12; i++) rect(px + Math.round(Math.sin(i / 4) * 1.5), base - 7 - i, 1, 1, p.landDark)
    const top = base - 19, sway = Math.round(Math.sin(t * 1.2))
    for (const [dx, dy, len] of [[-6, 1, 6], [1, 1, 6], [-4, -1, 4], [1, -1, 4]]) rect(px + dx + sway, top + dy, len, 1, p.land)
    rect(px - 7 + sway, top + 2, 1, 2, p.land); rect(px + 7 + sway, top + 2, 1, 2, p.land)
    // lighthouse
    const lx = ix + 6, lh = 18
    for (let i = 0; i < lh; i++) {
      const w = 5 - Math.floor(i / 8)
      rect(lx - Math.floor(w / 2), base - 6 - i, w, 1, Math.floor(i / 3) % 2 ? p.stripe : p.tower)
    }
    rect(lx - 2, base - 6 - lh - 1, 5, 1, p.landDark)
    const on = dark ? Math.sin(t * 2.4) > -0.2 : true
    rect(lx - 1, base - 6 - lh - 3, 3, 2, on ? p.lamp : p.landDark)
    rect(lx - 1, base - 6 - lh - 4, 3, 1, p.landDark)
    if (dark && on) {
      // sweeping beam
      const dir = Math.sin(t * 0.9) > 0 ? 1 : -1
      const len = Math.round(W * 0.18 * Math.abs(Math.sin(t * 0.9)))
      for (let i = 2; i < len; i++) {
        ctx.globalAlpha = 0.28 * (1 - i / len)
        const spread = Math.floor(i / 10)
        rect(lx + dir * i, base - 6 - lh - 2 - spread, 1, 1 + spread * 2, p.lamp)
      }
      ctx.globalAlpha = 1
    }
  }

  function draw(now) {
    const t = prefs.reduceMotion ? 12 : (now - start) / 1000
    const dark = theme === 'dark'
    const p = dark ? PALETTE.dark : PALETTE.light
    ctx.clearRect(0, 0, W, H)
    if (dark) drawStars(p, t)
    drawClouds(p, t, dark)
    const src = dark ? drawMoon(p, t) : drawSun(p, t)
    if (!dark) drawBirds(p, t)
    drawSea(p, t, src)
    drawIsland(p, t, dark)
  }

  function loop(now) {
    raf = requestAnimationFrame(loop)
    if (now - lastFrame < 83) return // ~12 fps
    lastFrame = now
    draw(now)
  }

  function update() {
    theme = prefs.theme
    cancelAnimationFrame(raf)
    running = false
    draw(performance.now())
    if (!prefs.reduceMotion && !document.hidden) {
      running = true
      raf = requestAnimationFrame(loop)
    }
  }

  layout()
  update()
  let resizeTimer
  window.addEventListener('resize', () => {
    clearTimeout(resizeTimer)
    resizeTimer = setTimeout(() => { if (layout()) draw(performance.now()) }, 120)
  })
  document.addEventListener('visibilitychange', () => {
    if (document.hidden) { cancelAnimationFrame(raf); running = false } else update()
  })
  prefs.on(update)
  return { get horizonRatio() { return horizon / H }, get running() { return running } }
}
