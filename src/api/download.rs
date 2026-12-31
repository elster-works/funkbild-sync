//! The owner catalogue includes every clip. Only ready MP4s may enter
//! the original download queue. A cut is an explicit, versioned export.
use super::{Access, Api, checked, get_json};
use crate::recent::{Clip, Response};
use anyhow::{Context, Result, ensure};
use reqwest::{StatusCode, header};
use serde::Deserialize;
use std::{
    io::{Read, Write},
    time::{Duration, Instant},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct LibraryClip {
    pub id: Uuid,
    pub clip: Clip,
    pub updated: OffsetDateTime,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Media {
    Original,
    Cut(String),
}

// Keep the exact server timestamp, including fractional seconds, to feed
// back as the inclusive updatedSince cursor.
fn timestamp<'de, D: serde::Deserializer<'de>>(d: D) -> Result<(OffsetDateTime, String), D::Error> {
    let raw = String::deserialize(d)?;
    let at = OffsetDateTime::parse(&raw, &Rfc3339).map_err(serde::de::Error::custom)?;
    Ok((at, raw))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    author_id: String,
    #[serde(deserialize_with = "timestamp")]
    updated_at: (OffsetDateTime, String),
    #[serde(flatten)]
    clip: Clip,
}

impl Item {
    fn owned(self, owner: &str) -> Result<LibraryClip> {
        ensure!(
            self.author_id == owner,
            "Funkbild returned a different account’s clip"
        );
        Ok(LibraryClip {
            id: Uuid::parse_str(&self.id)?,
            clip: self.clip,
            updated: self.updated_at.0,
        })
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    items: Vec<Item>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    next_cursor: Option<String>,
}

pub struct Listing {
    pub items: Vec<LibraryClip>,
    pub next: Option<String>,
    pub newest: Option<(OffsetDateTime, String)>,
}

impl Api {
    fn require_read(&self) -> Result<()> {
        ensure!(
            self.access == Access::Library,
            "Connect your library to read clips"
        );
        Ok(())
    }

    pub fn library_page(
        &self,
        owner: &str,
        since: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<Listing> {
        self.require_read()?;
        let mut req = self
            .get("/me/clips")
            .timeout(Duration::from_secs(15))
            .query(&[("limit", "50")]);
        if let Some(since) = since {
            req = req.query(&[("updatedSince", since)]);
        }
        if let Some(cursor) = cursor {
            req = req.query(&[("cursor", cursor)]);
        }
        let page: Page =
            serde_json::from_value(get_json(req)?).context("Invalid Funkbild clip list")?;
        let mut newest = None;
        let mut items = Vec::new();
        for item in page.items {
            if newest.as_ref().is_none_or(|last| &item.updated_at > last) {
                newest = Some(item.updated_at.clone());
            }
            items.push(item.owned(owner)?);
        }
        Ok(Listing {
            items,
            next: page.next_cursor,
            newest,
        })
    }

    // Always check ownership, including for restores from locally cached history.
    pub fn original(&self, owner: &str, id: &str) -> Result<LibraryClip> {
        self.require_read()?;
        let id = Uuid::parse_str(id)?;
        let item: Item = serde_json::from_value(get_json(
            self.get(&format!("/clips/{id}"))
                .timeout(Duration::from_secs(10)),
        )?)?;
        let source = item.owned(owner)?;
        source
            .clip
            .original_size()
            .context("The original isn’t ready to download")?;
        ensure!(source.id == id, "Unexpected clip ID");
        Ok(source)
    }

    /// Request the full JPEG for the detail view. Bound buffered responses.
    pub fn poster(&self, id: Uuid, version: &str) -> Result<Vec<u8>> {
        self.require_read()?;
        let response = checked(
            self.get(&format!("/clips/{id}/media/thumbnail"))
                .query(&[("v", version)])
                .timeout(Duration::from_secs(10))
                .send()?,
        )?;
        ensure!(
            response.status() == StatusCode::OK
                && response
                    .headers()
                    .get(header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|s| s.split(';').next() == Some("image/jpeg")),
            "Unexpected thumbnail type"
        );
        const MAX: u64 = 4 * 1024 * 1024;
        let mut bytes = Vec::new();
        response.take(MAX + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= MAX && bytes.starts_with(&[0xff, 0xd8]),
            "Invalid thumbnail"
        );
        Ok(bytes)
    }

    pub fn download(
        &self,
        source: &LibraryClip,
        media: &Media,
        output: &mut impl Write,
        mut progress: impl FnMut(u64, u64, f64) -> Result<()>,
    ) -> Result<()> {
        self.require_read()?;
        let original = source
            .clip
            .original_size()
            .context("Original unavailable")?;
        let (endpoint, mut expected) = match media {
            Media::Original => ("original", Some(original)),
            Media::Cut(version) => {
                ensure!(
                    source.clip.cut_version() == Some(version),
                    "The cut changed. Review it again."
                );
                ("source", None)
            }
        };
        let path = format!("/clips/{}/media/{endpoint}", source.id);
        let mut done = 0;
        let mut tag = None;
        let mut buffer = vec![0; 128 * 1024];
        let start = Instant::now();
        // Never join ranges from different originals. A replaced source or a
        // server ignoring If-Range causes the temporary file to be discarded.
        for attempt in 0..=2 {
            if let Some(total) = expected {
                progress(done, total, 0.)?;
            }
            // Use the blocking client's read timeout. A per-request deadline
            // would also cap the entire transfer, even on a healthy slow link.
            let mut req = self.get(&path);
            if let Some(ref etag) = tag {
                req = req
                    .header(header::RANGE, format!("bytes={done}-"))
                    .header(header::IF_RANGE, etag);
            }
            // Only a 404 for the clip itself should remove it from Library.
            let mut response = match checked(req.send()?) {
                Err(e) if super::not_found(&e) => {
                    let clip = self.clip(&source.id.to_string(), None)?;
                    if matches!(clip, Response::Missing) {
                        return Err(e);
                    }
                    let file = match media {
                        Media::Original => "original",
                        Media::Cut(_) => "current cut",
                    };
                    anyhow::bail!("The {file} is unavailable on Funkbild.");
                }
                response => response?,
            };
            let headers = response.headers();
            let etag = headers
                .get(header::ETAG)
                .filter(|v| v.as_bytes().starts_with(b"\"") && v.as_bytes().ends_with(b"\""));
            let mime = headers
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.split(';').next());
            if let Media::Cut(version) = media {
                let wanted = format!("\"src-{version}\"");
                ensure!(
                    etag.is_some_and(|v| v == wanted.as_str()),
                    "The cut changed. Review it again."
                );
            }
            let size = *expected.get_or_insert_with(|| response.content_length().unwrap_or(0));
            ensure!(
                size > 0
                    && mime == Some("video/mp4")
                    && response.content_length() == Some(size - done),
                "Funkbild returned an unexpected video type or size"
            );
            if let Some(ref previous) = tag {
                let range = format!("bytes {done}-{}/{}", size - 1, size);
                ensure!(
                    response.status() == StatusCode::PARTIAL_CONTENT
                        && etag == Some(previous)
                        && headers
                            .get(header::CONTENT_RANGE)
                            .is_some_and(|v| v == range.as_str()),
                    "Video changed during download"
                );
            } else {
                ensure!(response.status() == StatusCode::OK, "Incomplete video");
                tag = etag.cloned();
            }
            progress(done, size, 0.)?;
            let mut last = Instant::now();
            let before = done;
            while done < size {
                let n = match response.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                output
                    .write_all(&buffer[..n])
                    .context("Couldn’t save the video")?;
                done += n as u64;
                if last.elapsed() >= Duration::from_millis(200) || done == size {
                    last = Instant::now();
                    progress(
                        done,
                        size,
                        done as f64 / start.elapsed().as_secs_f64().max(0.001),
                    )?;
                }
            }
            if done == size {
                return Ok(());
            }
            ensure!(
                attempt < 2 && done > before && tag.is_some(),
                "Video download interrupted"
            );
        }
        unreachable!()
    }
}

#[cfg(test)]
mod tests;
