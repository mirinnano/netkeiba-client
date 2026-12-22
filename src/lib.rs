//! netkeiba の出馬表・オッズ・結果のページを取得して読む、非公式のクライアントです。
//!
//! netkeiba の運営とは無関係で、公式のものではありません。利用前に netkeiba の利用規約を確認してください。
//!
//! 取得は [`Client`]、解析は [`parse`] にあります。解析の関数は文字列を受け取るだけで、通信はしません。

#![forbid(unsafe_code)]

mod cache;
pub mod client;
pub mod error;
pub mod parse;
pub mod types;

pub use client::{Client, ClientBuilder};
pub use error::{Error, Result};
pub use types::*;
