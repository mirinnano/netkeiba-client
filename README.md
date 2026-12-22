# netkeiba-client

netkeiba の出馬表・オッズ・確定結果を取得して読む、非公式の Rust ライブラリです。

netkeiba の運営とは無関係で、公式なものではありません。

## できること

- 開催日カレンダー、1 日のレース一覧（中央・地方）
- 1 レース分の出馬表（過去 5 走つき。枠順が未確定なら仮の馬番を示す）
- 単勝・複勝、組み合わせ馬券（馬連・ワイド・馬単・3連複・3連単）のオッズ
- 確定結果と払戻
- 解析の関数（`netkeiba_client::parse`）は文字列を受け取るだけで、通信しません

## 使い方

```rust
use netkeiba_client::{Client, OddsStatus, Organizer};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new()?;

    let detail = client.race("202605010101").await?;
    if detail.odds == OddsStatus::NotOnSale {
        println!("オッズは未発売です");
    }
    for e in &detail.entries {
        println!("{} {} {:?}", e.umaban, e.horse_name, e.win_odds);
    }

    let venues = client.race_list("20261108", Organizer::Jra).await?;
    println!("{}", venues.len());
    Ok(())
}
```

レース ID を指定して表示する例:

```sh
cargo run --example race -- 202605010101
```

## リクエストの間隔

既定では、リクエストの開始時刻が前回から 1 秒以上あくように待ちます。
`Client` のクローンや、同時に呼んだ複数の処理も、この間隔を共有します。
`race` は複数のページを取るため、完了まで数秒かかることがあります。
間隔は `Client::builder().min_interval(...)` で変えられますが、短くしないことを推奨します。

## 断られたとき

403 か 429 が返ると、10 分間は通信せず、`Error::CoolingDown` を返します。時間は `cool_down(...)` で変えられます。

## ページの使い回し

`Client::builder().cache("pages", Duration::from_secs(60))` とすると、取ったページを保存し、期限内は通信しません。オッズも同じ期限で古くなるので、発走前は短くしてください。

## コマンド

結果を JSON で標準出力に書きます。

```sh
cargo run --bin netkeiba -- races 20261227
cargo run --bin netkeiba -- race 202606050811 --cache pages
```

## 注意

- 非公式のライブラリです。このライブラリはスクレイピングを許可するものではありません。
  netkeiba の[利用規約](https://www.netkeiba.com/info/kiyaku.html)を確認し、利用してよいかどうかは利用者が判断してください。
  規約の第 14 条は、取得したデータの私的利用の範囲を超える複製・販売・出版と、不特定多数が見られる状態に置くことを禁じています（2026 年 12 月に確認）。
- 断られたとき（403 など）に、それを避ける機能はありません。馬の全成績のページは 403 が返るため、対象にしていません。
- netkeiba のページの構成は、予告なく変わることがあります。想定と違うページは `Error::Parse` で返し、空の結果にはしません。
- テストは、合成した HTML と JSON で行っています。実際のページでは、2026 年 12 月に中央 3 レース・地方 1 レースで動作を確かめました。
- まだ発売されていないオッズは、エラーではなく `OddsStatus::NotOnSale` で返ります。
- 確定していない結果は、`race` では `payouts` が空になります。`race_result` ではエラー（`NotYetPublished`）になります。
- ライセンスは未定です。
