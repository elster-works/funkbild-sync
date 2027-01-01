//! Rune requests random-access bytes. Fetch only the current cut with the
//! signed-in client, keeping credentials out of native players and URLs.
use super::{Access, Api, checked};
use anyhow::{Context, Result, ensure};
use reqwest::{StatusCode, header};
use std::io::{self, Read};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use uuid::Uuid;

const BLOCK: u64 = 1024 * 1024;

struct Block {
    start: u64,
    bytes: Vec<u8>,
}

struct Source {
    api: Api,
    id: Uuid,
    version: String,
    size: u64,
    active: Weak<()>,
    block: Mutex<Block>,
}

impl Api {
    fn video_block(&self, id: Uuid, version: &str, start: u64) -> Result<(Block, u64)> {
        ensure!(self.access == Access::Library, "Library access required");
        let end = start.saturating_add(BLOCK - 1);
        let mut response = checked(
            self.get(&format!("/clips/{id}/media/source"))
                .query(&[("v", version)])
                .header(header::RANGE, format!("bytes={start}-{end}"))
                .timeout(Duration::from_secs(20))
                .send()?,
        )?;
        let headers = response.headers();
        let tag = format!("\"src-{version}\"");
        ensure!(
            response.status() == StatusCode::PARTIAL_CONTENT
                && headers.get(header::ETAG).is_some_and(|v| v == tag.as_str())
                && headers
                    .get(header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|mime| mime.split(';').next() == Some("video/mp4")),
            "The clip changed or playback is unavailable"
        );
        let range = headers
            .get(header::CONTENT_RANGE)
            .context("Missing playback range")?
            .to_str()?;
        let size: u64 = range
            .split_once('/')
            .context("Missing clip size")?
            .1
            .parse()?;
        ensure!(size > start, "Invalid clip size");
        let last = end.min(size - 1);
        let count = last - start + 1;
        ensure!(
            range == format!("bytes {start}-{last}/{size}")
                && response.content_length() == Some(count),
            "Wrong playback range"
        );
        let mut bytes = vec![0; count as usize];
        response.read_exact(&mut bytes)?;
        Ok((Block { start, bytes }, size))
    }

    pub fn playback(
        &self,
        id: Uuid,
        version: String,
        active: Weak<()>,
    ) -> Result<rune::MediaStream> {
        let (first, size) = self.video_block(id, &version, 0)?;
        Ok(rune::MediaStream::new(Arc::new(Source {
            api: self.clone(),
            id,
            version,
            size,
            active,
            block: Mutex::new(first),
        })))
    }
}

impl rune::ByteStream for Source {
    fn len(&self) -> u64 {
        self.size
    }
    fn mime(&self) -> &str {
        "video/mp4"
    }
    fn ext(&self) -> &str {
        "mp4"
    }

    fn read_at(&self, offset: u64, mut dst: &mut [u8]) -> io::Result<usize> {
        if offset >= self.size || dst.is_empty() {
            return Ok(0);
        }
        let mut block = self
            .block
            .lock()
            .map_err(|_| io::Error::other("Playback stopped"))?;
        let mut pos = offset;
        while pos < self.size && !dst.is_empty() {
            if self.active.strong_count() == 0 {
                return Err(io::Error::other("Playback cancelled"));
            }
            if pos < block.start || pos - block.start >= block.bytes.len() as u64 {
                let (next, size) = self
                    .api
                    .video_block(self.id, &self.version, pos)
                    .map_err(io::Error::other)?;
                if size != self.size {
                    return Err(io::Error::other("Clip size changed"));
                }
                *block = next;
            }
            let bytes = &block.bytes[(pos - block.start) as usize..];
            let n = bytes.len().min(dst.len());
            dst[..n].copy_from_slice(&bytes[..n]);
            dst = &mut dst[n..];
            pos += n as u64;
        }
        Ok((pos - offset) as usize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::tests::{request, test_api};
    use tiny_http::{Header, Response};

    #[test]
    fn playback_is_scoped_seekable_versioned_and_cancelled_on_exit() -> Result<()> {
        let (mut api, server) = test_api();
        let id = Uuid::new_v4();
        let active = Arc::new(());
        let open = |api: &Api| api.playback(id, "cut".into(), Arc::downgrade(&active));
        assert!(open(&api).is_err());
        api.access = Access::Library;
        let worker = std::thread::spawn(move || {
            let size = BLOCK + 4;
            for (start, tag) in [(0, "cut"), (BLOCK, "cut"), (0, "changed")] {
                let req = request(&server);
                assert_eq!(req.url(), format!("/api/v1/clips/{id}/media/source?v=cut"));
                let header = |name| {
                    req.headers()
                        .iter()
                        .find(|h| h.field.equiv(name))
                        .unwrap()
                        .value
                        .as_str()
                };
                assert_eq!(header("Authorization"), "Bearer scoped-token");
                assert_eq!(
                    header("Range"),
                    format!("bytes={start}-{}", start + BLOCK - 1)
                );
                let end = (start + BLOCK).min(size);
                let bytes = vec![if start == 0 { 1 } else { 2 }; (end - start) as usize];
                req.respond(
                    Response::from_data(bytes)
                        .with_chunked_threshold(usize::MAX)
                        .with_status_code(206)
                        .with_header(Header::from_bytes("Content-Type", "video/mp4").unwrap())
                        .with_header(Header::from_bytes("ETag", format!("\"src-{tag}\"")).unwrap())
                        .with_header(
                            Header::from_bytes(
                                "Content-Range",
                                format!("bytes {start}-{}/{size}", end - 1),
                            )
                            .unwrap(),
                        ),
                )
                .unwrap();
            }
        });
        let stream = open(&api)?;
        let mut bytes = [0; 8];
        assert_eq!(stream.read_at(BLOCK - 2, &mut bytes)?, 6);
        assert_eq!(bytes, [1, 1, 2, 2, 2, 2, 0, 0]);
        assert_eq!(stream.read_at(stream.len(), &mut bytes)?, 0);
        assert!(stream.read_at(0, &mut bytes).is_err());
        drop(active);
        assert!(stream.read_at(BLOCK, &mut bytes).is_err());
        worker.join().unwrap();
        Ok(())
    }
}
