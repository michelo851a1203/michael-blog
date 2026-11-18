// Lazy-loaded by app.js only when the browser has WebGPU, the user allows motion and the
// page is idle. Keeps the shaders.com engine (~250 KB br) off the critical rendering path.
export { createShader, isWebGPUSupported } from 'shaders/js'
