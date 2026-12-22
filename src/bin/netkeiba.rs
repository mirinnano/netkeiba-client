//! 取った結果を JSON で標準出力に書くコマンド。

use netkeiba_client::{Client, Organizer};
use std::time::Duration;

const USAGE: &str = "使い方:
  netkeiba dates [YYYYMMDD] [--nar]   開催日
  netkeiba races YYYYMMDD [--nar]     1 日のレース一覧
  netkeiba race レースID              出馬表・オッズ・結果
  netkeiba result レースID            結果と払戻
オプション:
  --cache DIR   取ったページを保存し、60 秒のあいだ使い回す
  --ttl 秒      使い回す時間を変える（--cache と一緒に使う）";

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    match run(std::env::args().skip(1)).await {
        Ok(json) => {
            println!("{json}");
            std::process::ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run(mut args: impl Iterator<Item = String>) -> Result<String, Box<dyn std::error::Error>> {
    let (mut words, mut organizer, mut dir, mut ttl) = (Vec::new(), Organizer::Jra, None, None);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--nar" => organizer = Organizer::Nar,
            "--cache" => dir = Some(args.next().ok_or(USAGE)?),
            "--ttl" => {
                ttl = Some(
                    args.next()
                        .and_then(|s| s.parse::<u64>().ok())
                        .ok_or(USAGE)?,
                )
            }
            s if s.starts_with('-') => return Err(USAGE.into()),
            _ => words.push(a),
        }
    }
    let mut builder = Client::builder();
    match (dir, ttl) {
        (Some(d), t) => builder = builder.cache(d, Duration::from_secs(t.unwrap_or(60))),
        (None, Some(_)) => return Err(USAGE.into()),
        (None, None) => {}
    }
    let client = builder.build()?;
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    Ok(match words.as_slice() {
        ["dates"] => serde_json::to_string_pretty(&client.kaisai_calendar(None, organizer).await?)?,
        ["dates", d] => {
            serde_json::to_string_pretty(&client.kaisai_calendar(Some(d), organizer).await?)?
        }
        ["races", d] => serde_json::to_string_pretty(&client.race_list(d, organizer).await?)?,
        ["race", id] => serde_json::to_string_pretty(&client.race(id).await?)?,
        ["result", id] => serde_json::to_string_pretty(&client.race_result(id).await?)?,
        _ => return Err(USAGE.into()),
    })
}
