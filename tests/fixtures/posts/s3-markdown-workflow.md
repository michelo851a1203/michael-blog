---
title: 我的寫作流程:Markdown 上傳 S3 就發佈
description: 用 aws s3 sync 一行指令發佈文章,圖片放 media 資料夾自動對應網址
date: 2026-10-28
tags: [aws, s3, workflow]
---

寫完 Markdown 後,只要同步到 S3 就完成發佈。

## 資料夾結構

```text
s3://my-blog-content/
├── posts/
│   ├── hello-rust-lambda-blog.md
│   └── htmx-accessibility.md
├── pages/
│   └── about.md
└── media/
    └── blog-cover.webp
```

## 同步指令

```bash
aws s3 sync ./content s3://my-blog-content/ --delete \
  --exclude ".DS_Store"
```

## 圖片路徑

在文章中寫 `![說明](media/cat.png)` 或 `![說明](images/cat.png)`,網站會自動轉成 `/media/...`,由 Lambda 從 S3 讀取並加上快取標頭。

```json
{
  "Version": "2012-10-17",
  "Statement": [
    { "Effect": "Allow", "Action": ["s3:GetObject", "s3:ListBucket"], "Resource": ["arn:aws:s3:::my-blog-content", "arn:aws:s3:::my-blog-content/*"] }
  ]
}
```
