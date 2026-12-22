//! 1 レースの出馬表とオッズを表示する例。
//!
//! 使い方: `cargo run --example race -- <レースIDまたは出馬表のURL>`

use netkeiba_client::Client;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(input) = std::env::args().nth(1) else {
        eprintln!("使い方: cargo run --example race -- <レースIDまたは出馬表のURL>");
        std::process::exit(2);
    };

    let client = Client::new()?;
    let detail = client.race(&input).await?;

    println!(
        "{} {} {} {}m",
        detail.info.venue, detail.info.race_num, detail.info.race_name, detail.info.distance
    );
    println!(
        "オッズ: {:?} / 確定: {}",
        detail.odds, detail.info.is_finished
    );
    if detail.info.provisional_umaban {
        println!("（馬番は仮です）");
    }
    for e in &detail.entries {
        let mark = if e.is_scratched { "取消" } else { "" };
        println!(
            "{:>2} {:<12} 単勝 {:?} 人気 {:?} {}",
            e.umaban, e.horse_name, e.win_odds, e.popularity, mark
        );
    }
    Ok(())
}
