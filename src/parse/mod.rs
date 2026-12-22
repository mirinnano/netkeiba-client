//! 解析。HTML と JSON の文字列から型を作る。通信は行わない。
//!
//! 想定と違うページは `Error::Parse` を返す。空の結果（未確定の結果など）は、その意味を呼び出し側が判断する。

mod common;
mod race_header;

pub mod calendar;
pub mod odds;
pub mod race_id;
pub mod race_list;
pub mod result;
pub mod shutuba;
pub mod shutuba_past;

pub use common::venue_name_from_code;
pub use race_id::parse_race_id;
