//! 出馬表（過去走なし、shutuba）を読む。過去 5 走の表が出ないレース（特別な競走など）で使う。

use super::common::{clean_text, sel};
use super::race_header::parse_race_header;
use crate::error::{Error, Result};
use crate::types::{HorseEntry, ShutubaPage};
use regex::Regex;
use scraper::Html;
use std::collections::HashMap;

/// 出馬表（過去走なし）のページを読む。
///
/// 表（`table.Shutuba_Table`）が無いときは `Error::Parse`。
/// 馬番が空の行は仮の馬番を振り、`provisional_umaban` を true にする。取消の馬は `is_scratched` を付けて残す。
/// この版には単勝・複勝の欄が無いので、`odds_keys` は空。
pub fn parse(html: &str, race_id: &str, source_url: &str) -> Result<ShutubaPage> {
    let doc = Html::parse_document(html);
    let mut info = parse_race_header(&doc, race_id, source_url)?;

    let table_sel = sel("table.Shutuba_Table");
    if doc.select(&table_sel).next().is_none() {
        return Err(Error::Parse {
            what: "出馬表の表（table.Shutuba_Table）が見つかりません".to_string(),
        });
    }

    let tr_sel = sel("table.Shutuba_Table tr.HorseList");
    let waku_sel = sel("td[class^='Waku']");
    let umaban_sel = sel("td[class^='Umaban']");
    let name_sel = sel("span.HorseName a");
    let barei_sel = sel("td.Barei");
    let weight_carried_sel = sel("td.Txt_C");
    let jockey_sel = sel("td.Jockey a");
    let trainer_sel = sel("td.Trainer a");
    let re_horse_id = Regex::new(r"/horse/(\d+)").expect("固定の正規表現");
    let re_jockey_id = Regex::new(r"/jockey/(?:result/recent/)?(\w+)").expect("固定の正規表現");
    let re_trainer_id = Regex::new(r"/trainer/(?:result/recent/)?(\w+)").expect("固定の正規表現");

    let mut entries = Vec::new();
    let mut any_provisional = false;
    for tr in doc.select(&tr_sel) {
        let Some(name_a) = tr.select(&name_sel).next() else {
            continue;
        };
        let horse_name = clean_text(&name_a.text().collect::<String>());
        if horse_name.is_empty() {
            continue;
        }
        let horse_id = name_a
            .value()
            .attr("href")
            .and_then(|h| re_horse_id.captures(h))
            .map(|c| c[1].to_string())
            .unwrap_or_default();
        let waku = tr
            .select(&waku_sel)
            .next()
            .and_then(|el| {
                clean_text(&el.text().collect::<String>())
                    .parse::<u32>()
                    .ok()
            })
            .unwrap_or(1);
        let real_umaban = tr.select(&umaban_sel).next().and_then(|el| {
            clean_text(&el.text().collect::<String>())
                .parse::<u32>()
                .ok()
        });
        let umaban = real_umaban.unwrap_or((entries.len() + 1) as u32);
        let is_scratched = tr.value().attr("class").unwrap_or("").contains("Cancel");
        any_provisional |= real_umaban.is_none() && !is_scratched;

        let sex_age = tr
            .select(&barei_sel)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .unwrap_or_default();
        let jockey_a = tr.select(&jockey_sel).next();
        let jockey_name = jockey_a
            .map(|el| clean_text(&el.text().collect::<String>()))
            .unwrap_or_default();
        let jockey_id = jockey_a
            .and_then(|el| el.value().attr("href"))
            .and_then(|h| re_jockey_id.captures(h))
            .map(|c| c[1].to_string())
            .unwrap_or_default();
        let trainer_a = tr.select(&trainer_sel).next();
        let trainer_name = trainer_a
            .map(|el| clean_text(&el.text().collect::<String>()))
            .unwrap_or_default();
        let trainer_id = trainer_a
            .and_then(|el| el.value().attr("href"))
            .and_then(|h| re_trainer_id.captures(h))
            .map(|c| c[1].to_string())
            .unwrap_or_default();
        // 斤量は 45 から 65 の範囲の最初の数字の欄
        let mut carried_weight = 56.0;
        for td in tr.select(&weight_carried_sel) {
            if let Ok(w) = clean_text(&td.text().collect::<String>()).parse::<f64>() {
                if (45.0..65.0).contains(&w) {
                    carried_weight = w;
                    break;
                }
            }
        }

        entries.push(HorseEntry {
            waku,
            umaban,
            horse_id,
            horse_name,
            sex_age,
            carried_weight,
            jockey_name,
            jockey_id,
            trainer_name,
            trainer_id,
            blinker: None,
            sire: String::new(),
            dam: String::new(),
            broodmare_sire: String::new(),
            running_style: "先".to_string(),
            interval_text: String::new(),
            body_weight: None,
            weight_diff: None,
            win_odds: None,
            place_odds_min: None,
            place_odds_max: None,
            popularity: None,
            is_scratched,
            past_runs: Vec::new(),
            actual_rank: None,
            actual_time: None,
            actual_last_3f: None,
        });
    }

    info.provisional_umaban = any_provisional;
    Ok(ShutubaPage {
        info,
        entries,
        odds_keys: HashMap::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://race.netkeiba.com/race/shutuba.html?race_id=202508030511";

    #[test]
    fn shutuba_fallback_extracts_horse_and_jockey_ids() {
        let html = r#"<html><body>
            <div class="RaceName">テストカップ</div>
            <div class="RaceData01">15:40発走 / 芝1600m (右 外) / 天候:晴 / 馬場:良</div>
            <div class="RaceData02"><span>3回</span><span>京都</span><span>5日目</span><span>G1</span></div>
            <table class="Shutuba_Table">
              <tr class="HorseList">
                <td class="Waku1">1</td><td class="Umaban1">1</td>
                <td><span class="HorseName"><a href="https://db.netkeiba.com/horse/9000000003/">テストホースC</a></span></td>
                <td class="Barei">牡4</td><td class="Txt_C">58.0</td>
                <td class="Jockey"><a href="https://db.netkeiba.com/jockey/result/recent/09103/">騎手C</a></td>
                <td class="Trainer"><a href="https://db.netkeiba.com/trainer/result/recent/09003/">テスト厩舎</a></td>
              </tr>
            </table></body></html>"#;
        let page = parse(html, "202508030511", URL).unwrap();
        let info = &page.info;
        assert_eq!(
            (info.surface.as_str(), info.direction.as_str()),
            ("芝", "右"),
            "芝1600m (右 外)"
        );
        assert!(info.race_class_text.contains("京都"));
        assert_eq!(page.entries.len(), 1);
        let e = &page.entries[0];
        assert_eq!(e.horse_id, "9000000003");
        assert_eq!(e.jockey_id, "09103");
        assert_eq!(e.trainer_id, "09003");
        assert_eq!(e.blinker, None);
        assert_eq!(e.horse_name, "テストホースC");
        assert!(!info.provisional_umaban);
        assert!(page.odds_keys.is_empty());

        let before = html.replace(
            r#"<td class="Umaban1">1</td>"#,
            r#"<td class="Umaban1"></td>"#,
        );
        let page = parse(&before, "202508030511", URL).unwrap();
        assert!(page.info.provisional_umaban);
    }

    #[test]
    fn missing_table_is_a_parse_error() {
        let html = r#"<div class="RaceName">テスト</div>
            <div class="RaceData01">15:40発走 / 芝1600m (右 外)</div>
            <div class="RaceData02"><span>京都</span></div>"#;
        assert!(matches!(
            parse(html, "202508030511", URL),
            Err(Error::Parse { .. })
        ));
    }
}
