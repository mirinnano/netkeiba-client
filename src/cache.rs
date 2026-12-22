//! 取ったページの保存。1 ページを 1 ファイルにする。

use crate::error::{Error, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

#[derive(Debug, Clone)]
pub(crate) struct PageCache {
    pub dir: PathBuf,
    pub ttl: Duration,
}

impl PageCache {
    /// 期限内のページ。無い・期限切れなら None。
    pub fn read(&self, url: &str) -> Result<Option<String>> {
        let path = self.path(url);
        let modified = match std::fs::metadata(&path).and_then(|m| m.modified()) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(failed(&path, e)),
        };
        // 時計が戻って経過時間を出せないときは、期限切れとみなす
        if !modified.elapsed().is_ok_and(|age| age < self.ttl) {
            return Ok(None);
        }
        let body = std::fs::read_to_string(&path).map_err(|e| failed(&path, e))?;
        // 1 行目の URL が違えば（ファイル名の衝突）、別のページなので使わない
        Ok(body
            .split_once('\n')
            .filter(|(head, _)| *head == url)
            .map(|(_, text)| text.to_string()))
    }

    /// 書きかけのファイルを読まれないよう、別名で書いてから置き換える。
    pub fn write(&self, url: &str, text: &str) -> Result<()> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        std::fs::create_dir_all(&self.dir).map_err(|e| failed(&self.dir, e))?;
        let path = self.path(url);
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("{}-{n}.tmp", std::process::id()));
        std::fs::write(&tmp, format!("{url}\n{text}")).map_err(|e| failed(&tmp, e))?;
        std::fs::rename(&tmp, &path).map_err(|e| failed(&path, e))
    }

    fn path(&self, url: &str) -> PathBuf {
        // FNV-1a。版が変わっても同じ名前になる
        let hash = url.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
        self.dir.join(format!("{hash:016x}.page"))
    }
}

fn failed(path: &Path, source: std::io::Error) -> Error {
    Error::Cache {
        path: path.display().to_string(),
        source,
    }
}
