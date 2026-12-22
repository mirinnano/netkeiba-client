//! エラー型。

use thiserror::Error as ThisError;

/// このクレートの Result。
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// 取得・解析の失敗。
#[derive(Debug, ThisError)]
pub enum Error {
    /// 接続や受信の失敗。
    #[error("通信エラー ({url}): {source}")]
    Network {
        url: String,
        #[source]
        source: reqwest::Error,
    },
    /// 404 以外の、成功でない HTTP ステータス。
    #[error("HTTP ステータス {status} ({url})")]
    HttpStatus { status: u16, url: String },
    /// 直前に断られた（403・429）ため、まだ送らない。残り時間が過ぎてから試す。
    #[error("断られたため、あと {} 秒は送りません", retry_after.as_secs())]
    CoolingDown { retry_after: std::time::Duration },
    /// ページの保存・読み出しの失敗。
    #[error("保存したページを扱えません ({path}): {source}")]
    Cache {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// ページやデータが存在しない（HTTP 404 のとき）。
    #[error("見つかりません: {what}")]
    NotFound { what: String },
    /// JSON として読めない。
    #[error("デコードできません ({what}): {source}")]
    Decode {
        what: String,
        #[source]
        source: serde_json::Error,
    },
    /// HTML の構成が想定と違い、必要な欄が見つからない。
    #[error("想定と違うページ構成です: {what}")]
    Parse { what: String },
    /// まだ公開されていない（オッズが未発売、結果が未確定など）。障害ではない。
    #[error("まだ公開されていません: {what}")]
    NotYetPublished { what: String },
    /// 入力（レース ID、日付、馬 ID）の形式が違う。
    #[error("入力が正しくありません: {0}")]
    InvalidInput(String),
    /// クライアントの設定が正しくない。
    #[error("設定が正しくありません: {0}")]
    Config(String),
}
