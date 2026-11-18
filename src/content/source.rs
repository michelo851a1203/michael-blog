//! Where Markdown and media come from: local disk (development) or S3 (production).
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use aws_sdk_s3::Client;
use time::OffsetDateTime;

use crate::config::SourceConfig;

#[derive(Debug, Clone)]
pub struct Entry {
    /// Key relative to the content root, e.g. `posts/hello.md`.
    pub key: String,
    /// Changes whenever the object changes (S3 ETag, or mtime+size locally).
    pub version: String,
    pub modified: OffsetDateTime,
}

#[derive(Clone)]
pub enum Source {
    Local { dir: PathBuf },
    S3 { client: Client, bucket: String, prefix: String },
}

/// Rejects `..`, absolute paths and other tricks so `/media/{*path}` can't escape the content root.
pub fn safe_key(key: &str) -> Option<String> {
    if key.is_empty() || key.len() > 512 || key.contains('\\') || key.contains('\0') {
        return None;
    }
    let p = Path::new(key);
    if p.components().all(|c| matches!(c, Component::Normal(_))) {
        Some(key.to_string())
    } else {
        None
    }
}

impl Source {
    pub async fn from_config(cfg: &SourceConfig) -> Self {
        match cfg {
            SourceConfig::Local { dir } => Source::Local { dir: dir.clone() },
            SourceConfig::S3 { bucket, prefix } => {
                let conf = aws_config::load_from_env().await;
                let mut b = aws_sdk_s3::config::Builder::from(&conf);
                // Allows testing against MinIO / LocalStack / moto via S3_ENDPOINT_URL.
                if let Ok(ep) = std::env::var("S3_ENDPOINT_URL") {
                    b = b.endpoint_url(ep).force_path_style(true);
                }
                Source::S3 { client: Client::from_conf(b.build()), bucket: bucket.clone(), prefix: prefix.clone() }
            }
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Source::Local { dir } => format!("local:{}", dir.display()),
            Source::S3 { bucket, prefix, .. } => format!("s3://{bucket}/{prefix}"),
        }
    }

    /// Lists Markdown files under `folder/` (non-recursive for local, recursive for S3).
    pub async fn list(&self, folder: &str) -> Result<Vec<Entry>> {
        match self {
            Source::Local { dir } => {
                let path = dir.join(folder);
                let mut out = Vec::new();
                let mut rd = match tokio::fs::read_dir(&path).await {
                    Ok(rd) => rd,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
                    Err(e) => return Err(e).with_context(|| format!("read_dir {}", path.display())),
                };
                while let Some(ent) = rd.next_entry().await? {
                    let name = ent.file_name().to_string_lossy().into_owned();
                    if !name.ends_with(".md") || name.starts_with('.') {
                        continue;
                    }
                    let meta = ent.metadata().await?;
                    let modified: OffsetDateTime = meta.modified().map(Into::into).unwrap_or_else(|_| OffsetDateTime::now_utc());
                    out.push(Entry {
                        key: format!("{folder}/{name}"),
                        version: format!("{}-{}", modified.unix_timestamp_nanos(), meta.len()),
                        modified,
                    });
                }
                Ok(out)
            }
            Source::S3 { client, bucket, prefix } => {
                let full_prefix = format!("{prefix}{folder}/");
                let mut out = Vec::new();
                let mut pages = client.list_objects_v2().bucket(bucket).prefix(&full_prefix).into_paginator().send();
                while let Some(page) = pages.next().await {
                    let page = page.with_context(|| format!("ListObjectsV2 s3://{bucket}/{full_prefix}"))?;
                    for obj in page.contents() {
                        let Some(key) = obj.key() else { continue };
                        if !key.ends_with(".md") {
                            continue;
                        }
                        let modified = obj
                            .last_modified()
                            .and_then(|d| OffsetDateTime::from_unix_timestamp(d.secs()).ok())
                            .unwrap_or_else(OffsetDateTime::now_utc);
                        out.push(Entry {
                            key: key.strip_prefix(prefix.as_str()).unwrap_or(key).to_string(),
                            version: obj.e_tag().unwrap_or_default().to_string(),
                            modified,
                        });
                    }
                }
                Ok(out)
            }
        }
    }

    pub async fn read_text(&self, key: &str) -> Result<String> {
        let bytes = self.read_bytes(key).await?.context("not found")?;
        String::from_utf8(bytes).with_context(|| format!("{key} is not valid UTF-8"))
    }

    /// Ok(None) when the object doesn't exist.
    pub async fn read_bytes(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let Some(key) = safe_key(key) else { bail!("invalid key") };
        match self {
            Source::Local { dir } => match tokio::fs::read(dir.join(&key)).await {
                Ok(b) => Ok(Some(b)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.into()),
            },
            Source::S3 { client, bucket, prefix } => {
                let full = format!("{prefix}{key}");
                match client.get_object().bucket(bucket).key(&full).send().await {
                    Ok(o) => Ok(Some(o.body.collect().await?.into_bytes().to_vec())),
                    Err(e) => {
                        if e.as_service_error().map(|s| s.is_no_such_key()).unwrap_or(false) {
                            Ok(None)
                        } else {
                            Err(anyhow::Error::new(e).context(format!("GetObject s3://{bucket}/{full}")))
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::safe_key;

    #[test]
    fn rejects_traversal() {
        assert!(safe_key("media/a.png").is_some());
        assert!(safe_key("../secret").is_none());
        assert!(safe_key("media/../../x").is_none());
        assert!(safe_key("/etc/passwd").is_none());
        assert!(safe_key("a\\b").is_none());
        assert!(safe_key("").is_none());
    }
}
