---
title: 用 Rust + Axum 在 AWS Lambda 上打造部落格
description : 從 S3 讀取 Markdown、伺服器端語法高亮,到 Lighthouse 全項 100 分的完整筆記
date: 2026-11-18
tags: [rust, aws, lambda, axum]
cover: media/blog-cover.webp
---

這個部落格本身就是一個實驗:**後端用 Rust + Axum**,部署在 **AWS Lambda + API Gateway**,文章以 Markdown 存在 **S3**,前端則用 **htmx** 做到像單頁應用一樣流暢的換頁。

> 重點摘要:把 Markdown 丟進 S3 的 `posts/` 資料夾,一分鐘內網站就會出現新文章,不需要重新部署。

## 架構總覽

| 元件 | 角色 | 備註 |
|------|------|------|
| API Gateway (HTTP API) | 對外入口 | `$default` stage,無路徑前綴 |
| Lambda (Rust, arm64) | 渲染 HTML | 冷啟動約 50ms |
| S3 | 存放 Markdown 與圖片 | `posts/`、`pages/`、`media/` |

## 讀取 S3 的文章

每次請求時,若快取超過 `CACHE_TTL_SECS` 秒,就重新列出 S3 物件,並**只下載 ETag 有變動的檔案**:

```rust title="src/content/mod.rs"
pub async fn catalog(&self) -> Result<Arc<Catalog>> {
    if let Some(c) = self.fresh().await {
        return Ok(c); // 快取仍新鮮
    }
    let _guard = self.refresh.lock().await;
    let previous = self.cached.read().await.as_ref().map(|c| c.catalog.clone());
    // 只重新解析有變動的文章 …
    todo!()
}
```

### 部署指令

```bash
# 以 arm64 編譯並部署
cargo lambda build --release --arm64
sam deploy --guided
```

### 設定檔範例

```toml title="Cargo.toml"
[profile.release]
lto = "thin"
codegen-units = 1
strip = true
```

## 前端:htmx 讓換頁更順

```html
<body hx-boost="true" hx-target="#main" hx-select="#main"
      hx-swap="outerHTML transition:true">
```

```ts
// 換頁後把焦點移到新頁面的 <h1>,讓螢幕閱讀器使用者從內容開始
document.body.addEventListener('htmx:afterSettle', () => {
  const h1 = document.querySelector<HTMLElement>('#main h1')
  h1?.focus({ preventScroll: true })
})
```

## 待辦清單

- [x] Markdown 渲染與語法高亮
- [x] 淺色 / 深色模式與三種字級
- [ ] 加入留言系統

![部落格封面:黃昏海景與蘋果章魚](media/blog-cover.webp "黃昏海景")

---

有任何問題歡迎透過 RSS 訂閱後續文章[^1]。

[^1]: RSS 位址為 `/feed.xml`。
