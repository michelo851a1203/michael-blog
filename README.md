# 蘋果章魚 MichaelHo 的技術手記

Rust + Axum 部落格。文章是放在 S3 的 Markdown,執行在 AWS Lambda + API Gateway (HTTP API),前端用 htmx,另外加上 shaders.com 的 WebGPU 天空和像素風場景。

- **淺色「黃昏海景」**:太陽在海平面上,有波光倒影、雲、海鷗和燈塔
- **深色「星空夜晚」**:有閃爍的星星、彎月、流星、月光倒影和會轉的燈塔光束
- 文字大小有三段(標準 / 大 / 特大),可以減少動態,還有「跟隨系統」配色
- 以 Lighthouse 四項 100 分、WCAG 2.2 AA、完整鍵盤操作和 VoiceOver 為目標來設計

## 架構

```
瀏覽器 ──► API Gateway (HTTP API, $default) ──► Lambda (Rust/Axum, arm64)
                                                   │  ListObjectsV2 + GetObject(只抓 ETag 有變的檔案)
                                                   ▼
                                    S3: posts/*.md · pages/about.md · media/*
```

| 路徑 | 說明 |
|---|---|
| `/` `/?page=N` | 首頁、分頁。htmx「載入更多」不必整頁重載 |
| `/posts/{slug}` | 文章。伺服器端語法高亮,附目錄、上下篇 |
| `/posts/{slug}.md` | 純 Markdown 版本(給 AEO / AI 代理讀) |
| `/tags` `/tags/{tag}` `/search?q=` `/about` | 標籤、搜尋(htmx 即時搜尋)、關於 |
| `/support` | 合作與贊助(有設定 `SPONSOR_LINKS` / `CONTACT_*` 時才有) |
| `/sitemap.xml` `/feed.xml` `/robots.txt` `/llms.txt` `/llms-full.txt` | SEO / AEO |
| `/media/{path}` | 從 S3 `media/` 讀圖片並加上快取標頭 |
| `/ads.txt` | 有設定 AdSense 時才會產生 |

## 文章格式

```md
---
title: <文章標題>
description : <文章副標題>
date: 2026-11-18            # 選填,預設用 S3 LastModified
updated: 2026-11-20         # 選填
tags: [rust, aws]           # 選填
cover: media/cover.webp     # 選填,作為 og:image
draft: true                 # 選填,設定後文章不顯示
---
(文章內容)
```

- 檔名就是網址:`posts/my-post.md` → `/posts/my-post`
- 圖片 `![說明](media/a.png)` 或 `![說明](images/a.png)` 會自動對應到 `/media/...`(S3 的 `media/`)
- Code block 支援 ```` ```rust title="src/main.rs" ```` 或 ```` ```rust:src/main.rs ````,有語言標籤和複製按鈕
- 支援表格、待辦清單、註腳、刪除線。內文用 `#` 開頭的標題會自動降一級,所以每頁只會有一個 `<h1>`

## 本機開發

```bash
make dev            # http://localhost:3000,讀取 ./content
make assets         # 改了 web/src 下的 CSS/JS 之後執行(需要 Node)
make test           # Rust 單元測試與 HTTP 整合測試
make e2e            # Playwright:Chrome / Firefox / WebKit(Safari)/ iPhone / iPad / Android
make lighthouse     # Lighthouse 行動版與桌面版(伺服器要先在 :3000 跑起來)
```

## 部署(AWS SAM)

```bash
pip install cargo-lambda   # 或 brew install cargo-lambda/tap/cargo-lambda
cp deploy/samconfig.example.toml deploy/samconfig.toml   # 改成你的 bucket 名稱與網址
make deploy
make sync BUCKET=<你的 bucket> DRY_RUN=1   # 先看會上傳/刪除哪些檔案
make sync BUCKET=<你的 bucket>             # 約 CACHE_TTL_SECS 秒後就會上線
```

文章同步完全依 git 決定，不會去列 S3：以「上次成功部署到 production 的 commit」為基準做
`git diff -- content/`，新增或修改的檔案上傳（上傳的是 commit 裡的版本，不是工作目錄），刪除的檔案從
S3 刪掉，改名視為刪舊檔 + 傳新檔，沒變的檔案完全不動。push 到 main 時 CI 會自動做同一件事。
`FROM=<commit>` 可指定基準；`FROM=--full` 會重傳全部檔案（只上傳、不刪除，救援用）。

| 環境變數 | 預設值 | 說明 |
|---|---|---|
| `SITE_URL` | `http://localhost:3000` | canonical、sitemap、feed 用的網址 |
| `S3_BUCKET` / `S3_PREFIX` | – | 設定後改從 S3 讀取內容 |
| `CONTENT_DIR` | `content` | 本機模式的內容資料夾 |
| `CACHE_TTL_SECS` | `60` | 隔多久重新列一次 S3(0 = 每個請求都列) |
| `ADSENSE_CLIENT` / `ADSENSE_SLOT_ARTICLE` / `ADSENSE_SLOT_LIST` | – | AdSense,留空表示不放廣告 |
| `AUTHOR_LINKS` | – | `GitHub=https://...,X=https://...` |
| `SPONSOR_LINKS` | – | `Buy Me a Coffee=https://...,Portaly=https://...`,贊助按鈕(第一個為主要按鈕) |
| `CONTACT_EMAIL` / `CONTACT_URL` | – | 合作洽詢信箱 / 表單網址。三者都留空時不顯示 `/support` 與文末合作贊助區塊 |
| `S3_ENDPOINT_URL` | – | 測試時指向 MinIO / LocalStack / moto |

## CI/CD(GitHub Actions)

`.github/workflows/ci-cd.yml`:每次 push / PR 跑 `cargo test`、靜態檔是否與 `web/src` 一致、Playwright(含 axe)、Lighthouse(只出報告)。推到 `main` 且測試通過後部署:改到程式/模板才重建 Lambda,改到 `content/` 才同步 S3。AWS 透過 OIDC 登入,不存放金鑰。

一次性設定:

```bash
aws cloudformation deploy --region ap-east-2 --stack-name apple-octopus-blog-github \
  --template-file deploy/github-oidc.yaml --capabilities CAPABILITY_IAM \
  --parameter-overrides GitHubRepo=<owner>/<repo> ContentBucketName=<bucket>
```

再到 GitHub repo 的 Settings → Secrets and variables → Actions 設定 `AWS_DEPLOY_ROLE_ARN`、`AWS_CFN_EXEC_ROLE_ARN`、`SITE_URL`(variables)與 `CONTENT_BUCKET`(secret);AdSense 等選填參數也放在 variables。

### 自訂網域(Cloudflare DNS)

`deploy/setup-domain.sh` 一次完成上面的 OIDC 設定、在 ACM 申請憑證(透過 Cloudflare API 自動加驗證記錄),並寫入所有 GitHub variables / secrets:

```bash
export CLOUDFLARE_API_TOKEN=...      # Cloudflare → My Profile → API Tokens → 「Edit zone DNS」,只限該網域
AWS_PROFILE=<profile> deploy/setup-domain.sh octoapple.dev <content-bucket>
```

之後每次部署,CI 都會把 `CUSTOM_DOMAIN_NAME` 的 CNAME(DNS only,apex 由 Cloudflare 自動 flatten)指向 API Gateway 的 regional 網域。憑證走 API Gateway regional endpoint,所以要在 stack 同一區(`ap-east-2`)申請,不是 `us-east-1`。設定自訂網域後,預設的 `execute-api` 網址會被停用(403),網域是唯一入口。

## 前端說明

- **htmx**:`hx-boost` 換頁時新的 `<main>` 以 CSS 動畫淡入並由下方滑入(不用具名 View Transition,iOS Safari 的快照會錯位)。換頁後焦點會移到新頁面的 `<h1>`,並透過 live region 播報。沒有 JavaScript 時網站一樣能用
- **shaders.com**:用的是 `shaders` npm 套件(MIT 引擎,免費元件不需登入),由 `web/build.mjs` 只打包 `MeshGradient` 和 `Pixelate`,約 250 KB(brotli)。使用者第一次互動後才延遲載入;沒有 WebGPU 的瀏覽器會改用 CSS 漸層
- **像素場景**:`web/src/scene.js` 用 Canvas 2D 以低解析度繪製,約 12 fps。分頁不在前景時暫停;使用者偏好減少動態時只畫一張靜止畫面
- 所有靜態檔都在編譯時嵌入 binary,並預先壓縮成 br/gz,網址帶內容雜湊、設定為 immutable 快取
