//! Rune requests random-access bytes. Fetch only the current cut with the
//! signed-in client, keeping credentials out of native players and URLs.
use super::{Api, checked};
use anyhow::{Context, Result, ensure};
use reqwest::{StatusCode, header};
use std::collections::VecDeque;
use std::io::{self, Read};
use std::sync::{Arc, Mutex, OnceLock, Weak, mpsc};
use std::time::Duration;
use uuid::Uuid;

const BLOCK: u64 = 512 * 1024;
const CACHE_BLOCKS: usize = 8;
const AHEAD: usize = 2;

struct Block {
    start: u64,
    bytes: OnceLock<Result<Vec<u8>>>,
}

struct Source {
    api: Api,
    id: Uuid,
    version: String,
    rendition: Option<String>,
    size: u64,
    active: Weak<()>,
    blocks: Mutex<VecDeque<Arc<Block>>>,
    prefetch: [mpsc::SyncSender<Arc<Block>>; AHEAD],
}

impl Api {
    fn video_block(
        &self,
        id: Uuid,
        version: &str,
        rendition: Option<&str>,
        start: u64,
    ) -> Result<(Vec<u8>, u64)> {
        let (path, prefix) = if let Some(name) = rendition {
            ensure!(
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')),
                "Invalid rendition name"
            );
            (format!("/clips/{id}/media/renditions/{name}"), "rnd")
        } else {
            (format!("/clips/{id}/media/source"), "src")
        };
        let end = start.saturating_add(BLOCK - 1);
        let mut response = checked(
            self.get(&path)
                .query(&[("v", version)])
                .header(header::RANGE, format!("bytes={start}-{end}"))
                .timeout(Duration::from_secs(20))
                .send()?,
        )?;
        let headers = response.headers();
        let tag = format!("\"{prefix}-{version}\"");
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
        Ok((bytes, size))
    }

    pub fn playback(
        &self,
        id: Uuid,
        version: String,
        rendition: Option<String>,
        active: Weak<()>,
    ) -> Result<rune::MediaStream> {
        let (first, size) = self.video_block(id, &version, rendition.as_deref(), 0)?;
        let (prefetch, receivers): (Vec<_>, Vec<_>) =
            (0..AHEAD).map(|_| mpsc::sync_channel(1)).unzip();
        let source = Arc::new(Source {
            api: self.clone(),
            id,
            version,
            rendition,
            size,
            active,
            blocks: Mutex::new(VecDeque::from([Arc::new(Block {
                start: 0,
                bytes: OnceLock::from(Ok(first)),
            })])),
            prefetch: prefetch.try_into().unwrap(),
        });
        // Bounded per-stream workers. A seek never queues behind speculative reads.
        for rx in receivers {
            let weak = Arc::downgrade(&source);
            std::thread::spawn(move || {
                while let Ok(block) = rx.recv() {
                    let Some(source) = weak.upgrade() else { break };
                    if source.active.strong_count() == 0 {
                        break;
                    }
                    if Arc::strong_count(&block) > 1 {
                        let _ = source.fetch(&block);
                    }
                }
            });
        }
        Ok(rune::MediaStream::new(source))
    }
}

impl Source {
    // Share an in-flight range between decoder reads and read-ahead. Never
    // hold the cache lock while waiting for the server.
    fn fetch<'a>(&self, block: &'a Block) -> io::Result<&'a [u8]> {
        let data = block.bytes.get_or_init(|| {
            let (bytes, size) = self.api.video_block(
                self.id,
                &self.version,
                self.rendition.as_deref(),
                block.start,
            )?;
            ensure!(size == self.size, "Clip size changed");
            Ok(bytes)
        });
        if self.active.strong_count() == 0 {
            return Err(io::Error::other("Playback cancelled"));
        }
        data.as_deref().map_err(|e| io::Error::other(e.to_string()))
    }

    fn block(&self, pos: u64) -> io::Result<Arc<Block>> {
        let start = pos / BLOCK * BLOCK;
        let mut blocks = self
            .blocks
            .lock()
            .map_err(|_| io::Error::other("Playback stopped"))?;
        // The initial block has no read-ahead yet. Prime it on the first read.
        if (blocks.len() > 1 || self.size <= BLOCK)
            && let Some(last) = blocks.back().filter(|b| b.start == start)
        {
            return Ok(last.clone());
        }
        let current = blocks
            .iter()
            .position(|b| b.start == start)
            .and_then(|i| blocks.remove(i))
            .unwrap_or_else(|| {
                Arc::new(Block {
                    start,
                    bytes: OnceLock::new(),
                })
            });
        for distance in 1..=AHEAD {
            let next = start.saturating_add(distance as u64 * BLOCK);
            let tx = &self.prefetch[(next / BLOCK) as usize % AHEAD];
            if next >= self.size {
                break;
            }
            if let Some(index) = blocks.iter().position(|b| b.start == next) {
                let cached = blocks.remove(index).unwrap();
                blocks.push_back(cached);
            } else {
                let block = Arc::new(Block {
                    start: next,
                    bytes: OnceLock::new(),
                });
                if tx.try_send(block.clone()).is_ok() {
                    blocks.push_back(block);
                }
            }
        }
        blocks.push_back(current.clone());
        while blocks.len() > CACHE_BLOCKS {
            blocks.pop_front();
        }
        Ok(current)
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
        let mut pos = offset;
        while pos < self.size && !dst.is_empty() {
            if self.active.strong_count() == 0 {
                return Err(io::Error::other("Playback cancelled"));
            }
            let block = self.block(pos)?;
            let bytes = &self.fetch(&block)?[(pos - block.start) as usize..];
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
    fn rendition_requires_its_own_version_and_a_single_path_segment() -> Result<()> {
        let (api, server) = test_api();
        let id = Uuid::new_v4();
        let active = Arc::new(());
        let open =
            |name: &str| api.playback(id, "v2".into(), Some(name.into()), Arc::downgrade(&active));
        assert!(open("../source").is_err());
        assert!(server.try_recv()?.is_none());
        let worker = std::thread::spawn(move || {
            for tag in ["src-v2", "rnd-v1", "rnd-v2"] {
                let req = request(&server);
                assert_eq!(
                    req.url(),
                    format!("/api/v1/clips/{id}/media/renditions/720p?v=v2")
                );
                req.respond(
                    Response::from_data(vec![1, 2, 3, 4])
                        .with_status_code(206)
                        .with_header(Header::from_bytes("Content-Type", "video/mp4").unwrap())
                        .with_header(Header::from_bytes("ETag", format!("\"{tag}\"")).unwrap())
                        .with_header(Header::from_bytes("Content-Range", "bytes 0-3/4").unwrap()),
                )
                .unwrap();
            }
        });
        assert!(open("720p").is_err());
        assert!(open("720p").is_err());
        let stream = open("720p")?;
        let mut bytes = [0; 4];
        assert_eq!(stream.read_at(0, &mut bytes)?, 4);
        worker.join().unwrap();
        Ok(())
    }

    #[test]
    fn reading_the_first_bytes_pipelines_both_upcoming_ranges() -> Result<()> {
        let (api, server) = test_api();
        let id = Uuid::new_v4();
        let active = Arc::new(());
        let reply = |req: tiny_http::Request, start: u64| {
            let range = format!("bytes {start}-{}/{}", start + BLOCK - 1, BLOCK * 3);
            req.respond(
                Response::from_data(vec![(start / BLOCK) as u8; BLOCK as usize])
                    .with_chunked_threshold(usize::MAX)
                    .with_status_code(206)
                    .with_header(Header::from_bytes("Content-Type", "video/mp4").unwrap())
                    .with_header(Header::from_bytes("ETag", "\"src-cut\"").unwrap())
                    .with_header(Header::from_bytes("Content-Range", range).unwrap()),
            )
            .unwrap();
        };
        let worker = std::thread::spawn(move || {
            reply(request(&server), 0);
            // Neither request can wait for the other response.
            let a = request(&server);
            let b = request(&server);
            let mut offsets = Vec::new();
            for req in [a, b] {
                let range = req
                    .headers()
                    .iter()
                    .find(|h| h.field.equiv("Range"))
                    .unwrap();
                let start: u64 = range
                    .value
                    .as_str()
                    .strip_prefix("bytes=")
                    .unwrap()
                    .split_once('-')
                    .unwrap()
                    .0
                    .parse()
                    .unwrap();
                offsets.push(start);
                reply(req, start);
            }
            offsets.sort();
            assert_eq!(offsets, [BLOCK, 2 * BLOCK]);
        });
        let stream = api.playback(id, "cut".into(), None, Arc::downgrade(&active))?;
        let mut bytes = [0; 2];
        stream.read_at(0, &mut bytes)?;
        worker.join().unwrap();
        stream.read_at(2 * BLOCK - 1, &mut bytes)?;
        assert_eq!(bytes, [1, 2]);
        Ok(())
    }

    #[test]
    fn playback_is_seekable_versioned_and_cancelled_on_exit() -> Result<()> {
        let (api, server) = test_api();
        let id = Uuid::new_v4();
        let active = Arc::new(());
        let open = |api: &Api| api.playback(id, "cut".into(), None, Arc::downgrade(&active));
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
        // A metadata probe at the beginning must not evict sequential video data.
        assert_eq!(stream.read_at(0, &mut bytes)?, 8);
        assert_eq!(bytes, [1; 8]);
        assert!(open(&api).is_err());
        drop(active);
        assert!(stream.read_at(BLOCK, &mut bytes).is_err());
        worker.join().unwrap();
        Ok(())
    }
}
