---
title: htmx 也能做到無障礙:焦點管理與螢幕閱讀器播報
description: hx-boost 換頁後 VoiceOver 不知道頁面變了?用 live region 與焦點移動解決
date: 2026-11-10
tags: [htmx, a11y, frontend]
---

用 `hx-boost` 換頁雖然很順,但**螢幕閱讀器不會知道頁面已經換了**。這篇整理我在部落格裡的做法。

## 問題在哪裡

傳統換頁時,瀏覽器會重新載入頁面,VoiceOver 會從頭開始朗讀。但 htmx 只替換 `#main` 的內容,焦點仍停在剛剛按下的連結上。

## 解法一:移動焦點

```js
const h1 = main.querySelector('h1')
h1.setAttribute('tabindex', '-1')
h1.focus({ preventScroll: true })
```

## 解法二:live region 播報

```html
<div id="announcer" role="status" aria-live="polite" aria-atomic="true"
     class="visually-hidden"></div>
```

```js
function announce(msg) {
  const el = document.getElementById('announcer')
  el.textContent = ''
  setTimeout(() => { el.textContent = msg }, 120)
}
```

## 檢查清單

1. 每頁只有一個 `<h1>`
2. 鍵盤可以操作所有功能,且焦點樣式清楚
3. 對比至少 4.5:1(WCAG 2.2 AA)
4. 尊重 `prefers-reduced-motion`
