//! 出馬表（過去 5 走つき、shutuba_past）を読む。

use super::common::{
    clean_text, detect_surface, parse_grade_from_classes, parse_time_to_seconds,
    race_name_from_link, sel,
};
use super::race_header::parse_race_header;
use crate::error::{Error, Result};
use crate::types::{HorseEntry, PastRun, ShutubaPage};
use regex::Regex;
use scraper::{ElementRef, Html};
use std::collections::HashMap;

/// 出馬表（過去走つき）のページを読む。
///
/// - 表（`#sort_table` か `table.Shutuba_Past5_Table`）が無いときは `Error::Parse`。呼び出し側は出馬表（shutuba）へ回す。
/// - 馬番が空の行（枠順が未確定）は、並び順で仮の馬番を振る。その場合は `provisional_umaban` を true にする。
/// - 取消・競走除外の馬は `is_scratched` を true にして残す。頭数には数えない（呼び出し側で数える）。
/// - 脚質が無いときは、過去走の 1 角の位置から推定する。
pub fn parse(html: &str, race_id: &str, source_url: &str) -> Result<ShutubaPage> {
    let doc = Html::parse_document(html);
    let mut info = parse_race_header(&doc, race_id, source_url)?;

    let table = doc
        .select(&sel("#sort_table, table.Shutuba_Past5_Table"))
        .next()
        .ok_or_else(|| Error::Parse {
            what: "出馬表の表（#sort_table）が見つかりません".to_string(),
        })?;

    let tr_sel = sel("tr.HorseList");
    let td_sel = sel("td");
    let h01_sel = sel(".Horse01");
    let h02_sel = sel(".Horse02");
    let h02_a_sel = sel(".Horse02 a");
    let mark_sel = sel("span.Mark");
    let h03_sel = sel(".Horse03");
    let h04_sel = sel(".Horse04");
    let h05_sel = sel(".Horse05");
    let h05_a_sel = sel(".Horse05 a[href*='/trainer/']");
    let h06_sel = sel(".Horse06");
    let kyakusitu_sel = sel("span.kyakusitu, div.Type span");
    let weight_sel = sel(".Horse07 div.Weight");
    let popular_sel = sel(".Horse07 div.Popular");
    let odds_span_sel = sel("span[id^='odds-1_']");
    let jockey_td_sel = sel("td.Jockey");
    let barei_sel = sel("span.Barei");
    let jockey_a_sel = sel("a[href*='/jockey/']");
    let span_sel = sel("span");
    let past_td_sel = sel("td.Past");

    let re_horse_id = Regex::new(r"/horse/(\d+)").expect("固定の正規表現");
    let re_jockey_id = Regex::new(r"/jockey/(?:result/recent/)?(\w+)").expect("固定の正規表現");
    let re_trainer_id = Regex::new(r"/trainer/(?:result/recent/)?(\w+)").expect("固定の正規表現");
    let re_weight = Regex::new(r"(\d{3})kg(?:\(([+-]?\d+)\))?").expect("固定の正規表現");
    let re_inline_odds = Regex::new(r"(\d+\.\d+)").expect("固定の正規表現");
    let re_inline_pop = Regex::new(r"\((\d+)人気\)").expect("固定の正規表現");

    let mut entries = Vec::new();
    let mut odds_keys = HashMap::new();
    let mut any_provisional = false;

    for tr in table.select(&tr_sel) {
        let tr_class = tr.value().attr("class").unwrap_or("");
        let tr_html = tr.inner_html();
        let is_scratched = tr_class.contains("Cancel")
            || tr_html.contains("Cancel_NoData")
            || tr_html.contains("Cancel_Txt");

        let tds: Vec<_> = tr.select(&td_sel).collect();
        if tds.len() < 3 {
            continue;
        }

        let provisional_waku = (((entries.len() / 2) % 8) + 1) as u32;
        let waku = clean_text(&tds[0].text().collect::<String>())
            .parse::<u32>()
            .unwrap_or(provisional_waku);
        let real_umaban = clean_text(&tds[1].text().collect::<String>())
            .parse::<u32>()
            .ok();
        let umaban = real_umaban.unwrap_or((entries.len() + 1) as u32);

        if let Some(odds_sp) = tr.select(&odds_span_sel).next() {
            if let Some(num_str) = odds_sp
                .value()
                .attr("id")
                .and_then(|id| id.strip_prefix("odds-1_"))
            {
                if let Ok(k) = num_str.parse::<u32>() {
                    odds_keys.insert(umaban, k);
                }
            }
        }

        let Some(h02_a) = tr.select(&h02_a_sel).next() else {
            continue;
        };
        let horse_name = clean_text(&h02_a.text().collect::<String>());
        if horse_name.is_empty() {
            continue;
        }
        let horse_id = h02_a
            .value()
            .attr("href")
            .and_then(|h| re_horse_id.captures(h))
            .map(|c| c[1].to_string())
            .unwrap_or_default();

        any_provisional |= real_umaban.is_none() && !is_scratched;

        let sire = tr
            .select(&h01_sel)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .unwrap_or_default();
        let dam = tr
            .select(&h03_sel)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .unwrap_or_default();
        let broodmare_sire = tr
            .select(&h04_sel)
            .next()
            .map(|el| {
                clean_text(&el.text().collect::<String>())
                    .trim_matches(|c| c == '(' || c == ')')
                    .to_string()
            })
            .unwrap_or_default();
        // 馬名の欄に B の印があればブリンカー着用
        let blinker = tr.select(&h02_sel).next().map(|h2| {
            h2.select(&mark_sel)
                .any(|m| clean_text(&m.text().collect::<String>()) == "B")
        });
        let trainer_name = tr
            .select(&h05_sel)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .unwrap_or_default();
        let trainer_id = tr
            .select(&h05_a_sel)
            .next()
            .and_then(|a| a.value().attr("href"))
            .and_then(|h| re_trainer_id.captures(h))
            .map(|c| c[1].to_string())
            .unwrap_or_default();

        let running_style = tr
            .select(&kyakusitu_sel)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .unwrap_or_default();

        let interval_text = tr
            .select(&h06_sel)
            .next()
            .map(|el| {
                clean_text(&el.text().collect::<String>())
                    .replace(&running_style, "")
                    .trim()
                    .to_string()
            })
            .unwrap_or_default();

        let weight_txt = tr
            .select(&weight_sel)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .unwrap_or_default();
        let (body_weight, weight_diff) = match re_weight.captures(&weight_txt) {
            Some(caps) => (
                caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok()),
                caps.get(2).and_then(|m| m.as_str().parse::<i32>().ok()),
            ),
            None => (None, None),
        };

        // 出馬表の .Horse07 div.Popular に単勝と人気が出ていれば読む（地方競馬の表示）
        let mut inline_win_odds = None;
        let mut inline_popularity = None;
        if let Some(pop_el) = tr.select(&popular_sel).next() {
            let pop_txt = clean_text(&pop_el.text().collect::<String>());
            inline_win_odds = re_inline_odds
                .captures(&pop_txt)
                .and_then(|c| c[1].parse::<f64>().ok())
                .filter(|&v| v > 0.0);
            inline_popularity = re_inline_pop
                .captures(&pop_txt)
                .and_then(|c| c[1].parse::<u32>().ok())
                .filter(|&p| p > 0);
        }

        let mut sex_age = String::new();
        let mut jockey_name = String::new();
        let mut jockey_id = String::new();
        let mut carried_weight = 56.0;

        if let Some(j_td) = tr.select(&jockey_td_sel).next() {
            let mut raw_barei_full = String::new();
            if let Some(b_el) = j_td.select(&barei_sel).next() {
                raw_barei_full = clean_text(&b_el.text().collect::<String>());
                // 10歳以上の馬（例: "牡10"）を切り捨てないよう「性1文字 + 連続する数字」を抽出
                let mut chs = raw_barei_full.chars();
                if let Some(sex_ch) = chs.next() {
                    let digits: String = chs.take_while(|c| c.is_ascii_digit()).collect();
                    sex_age = format!("{sex_ch}{digits}");
                }
            }
            if let Some(j_a) = j_td.select(&jockey_a_sel).next() {
                jockey_name = clean_text(&j_a.text().collect::<String>());
                jockey_id = j_a
                    .value()
                    .attr("href")
                    .and_then(|h| re_jockey_id.captures(h))
                    .map(|c| c[1].to_string())
                    .unwrap_or_default();
                // 減量記号（★▲△☆◇）が <a> の外（td.Jockey 直下）にある場合も補完する
                if !jockey_name
                    .chars()
                    .any(|c| matches!(c, '★' | '▲' | '△' | '☆' | '◇'))
                {
                    let td_all = clean_text(&j_td.text().collect::<String>());
                    if let Some(mark) = td_all
                        .chars()
                        .find(|c| matches!(c, '★' | '▲' | '△' | '☆' | '◇'))
                    {
                        jockey_name = format!("{mark}{jockey_name}");
                    }
                }
            }
            // 斤量は、45 から 65 の範囲の数字の欄を読む
            for sp in j_td.select(&span_sel) {
                let t = clean_text(&sp.text().collect::<String>());
                if let Ok(w) = t.parse::<f64>() {
                    if (45.0..65.0).contains(&w) {
                        carried_weight = w;
                    }
                }
            }
            // 地方競馬では騎手名が <a> の外の直接のテキストにある
            if jockey_name.is_empty() {
                for text_node in j_td.text() {
                    let t = clean_text(text_node);
                    if !t.is_empty()
                        && t != raw_barei_full
                        && t != sex_age
                        && t.parse::<f64>().is_err()
                    {
                        jockey_name = t;
                        break;
                    }
                }
            }
        }

        let mut past_runs = Vec::new();
        for p_td in tr.select(&past_td_sel) {
            if let Some(run) = parse_past_run(p_td) {
                past_runs.push(run);
            }
        }

        // 脚質の欄が無ければ、過去走の 1 角の位置から推定する
        let inferred_style = if !running_style.is_empty() {
            running_style
        } else {
            infer_running_style_from_past(&past_runs)
        };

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
            blinker,
            sire,
            dam,
            broodmare_sire,
            running_style: inferred_style,
            interval_text,
            body_weight,
            weight_diff,
            win_odds: inline_win_odds,
            place_odds_min: None,
            place_odds_max: None,
            popularity: inline_popularity,
            is_scratched,
            past_runs,
            actual_rank: None,
            actual_time: None,
            actual_last_3f: None,
        });
    }

    info.provisional_umaban = any_provisional;
    Ok(ShutubaPage {
        info,
        entries,
        odds_keys,
    })
}

/// 過去走の 1 角の位置と頭数から、脚質を推定する（平均の位置の比で決める）。
fn infer_running_style_from_past(past_runs: &[PastRun]) -> String {
    if past_runs.is_empty() {
        return "先".to_string();
    }
    let mut sum_ratio = 0.0;
    let mut count = 0;
    for r in past_runs {
        let first_corner = r
            .passage
            .split('-')
            .next()
            .and_then(|s| s.parse::<f64>().ok());
        let heads = r.head_count.unwrap_or(16) as f64;
        if let Some(pos) = first_corner {
            sum_ratio += pos / heads.max(1.0);
            count += 1;
        }
    }
    if count == 0 {
        return "先".to_string();
    }
    let avg = sum_ratio / (count as f64);
    if avg <= 0.15 {
        "逃".to_string()
    } else if avg <= 0.40 {
        "先".to_string()
    } else if avg <= 0.72 {
        "差".to_string()
    } else {
        "追".to_string()
    }
}

/// 過去走 1 行を読む（`td.Past` の中の `div.Data_Item`）。項目が無ければ None。
fn parse_past_run(td: ElementRef) -> Option<PastRun> {
    let item = td.select(&sel("div.Data_Item")).next()?;

    let d01_sel = sel("div.Data01 span");
    let num_sel = sel("div.Data01 span.Num");
    let d02_sel = sel("div.Data02 a");
    let d05_sel = sel("div.Data05");
    let d05_strong_sel = sel("div.Data05 strong");
    let d03_sel = sel("div.Data03");
    let d06_sel = sel("div.Data06");
    let d07_sel = sel("div.Data07");

    let d01_first = item
        .select(&d01_sel)
        .next()
        .map(|el| clean_text(&el.text().collect::<String>()))
        .unwrap_or_default();
    let mut parts01 = d01_first.split_whitespace();
    let date = parts01.next().unwrap_or("").to_string();
    let venue = parts01.next().unwrap_or("").to_string();

    let finish_rank = item.select(&num_sel).next().and_then(|el| {
        clean_text(&el.text().collect::<String>())
            .parse::<u32>()
            .ok()
    });

    let d02_el = item.select(&d02_sel).next();
    let race_name = d02_el.map(race_name_from_link).unwrap_or_default();
    let grade = d02_el.and_then(|el| parse_grade_from_classes(&el.inner_html()));

    let d05_txt = item
        .select(&d05_sel)
        .next()
        .map(|el| clean_text(&el.text().collect::<String>()))
        .unwrap_or_default();
    let track_cond = item
        .select(&d05_strong_sel)
        .next()
        .map(|el| clean_text(&el.text().collect::<String>()))
        .unwrap_or_else(|| "良".to_string());

    let surface = detect_surface(&d05_txt);

    let re_dist = Regex::new(r"(\d{3,4})").expect("固定の正規表現");
    let distance = re_dist
        .captures(&d05_txt)
        .and_then(|c| c[1].parse::<u32>().ok())
        .unwrap_or(1600);

    let re_time = Regex::new(r"(\d+:\d{2}\.\d|\d{2}\.\d)").expect("固定の正規表現");
    let time_str = re_time
        .captures(&d05_txt)
        .map(|c| c[1].to_string())
        .unwrap_or_default();
    let time_sec = parse_time_to_seconds(&time_str);

    // Data03: "18頭 6番 1人 テスト騎手 55.0"
    let d03_txt = item
        .select(&d03_sel)
        .next()
        .map(|el| clean_text(&el.text().collect::<String>()))
        .unwrap_or_default();

    let re_head = Regex::new(r"(\d+)頭").expect("固定の正規表現");
    let re_umaban = Regex::new(r"(\d+)番").expect("固定の正規表現");
    let re_pop = Regex::new(r"(\d+)人").expect("固定の正規表現");
    let re_weight = Regex::new(r"(\d{2}\.\d)").expect("固定の正規表現");

    let head_count = re_head
        .captures(&d03_txt)
        .and_then(|c| c[1].parse::<u32>().ok());
    let horse_num = re_umaban
        .captures(&d03_txt)
        .and_then(|c| c[1].parse::<u32>().ok());
    let popularity = re_pop
        .captures(&d03_txt)
        .and_then(|c| c[1].parse::<u32>().ok());
    let carried_weight = re_weight
        .captures(&d03_txt)
        .and_then(|c| c[1].parse::<f64>().ok());

    // 騎手名は、頭数・番・人気・数字以外で最初のトークン
    let jockey = d03_txt
        .split_whitespace()
        .find(|token| {
            !token.ends_with('頭')
                && !token.ends_with('番')
                && !token.ends_with('人')
                && token.parse::<f64>().is_err()
        })
        .unwrap_or("")
        .to_string();

    // Data06: "6-7-7-3 (33.6) 476(+10)"
    let d06_txt = item
        .select(&d06_sel)
        .next()
        .map(|el| clean_text(&el.text().collect::<String>()))
        .unwrap_or_default();
    let passage = d06_txt
        .split_whitespace()
        .next()
        .filter(|s| s.contains('-'))
        .unwrap_or("")
        .to_string();
    let re_3f = Regex::new(r"\((\d{2}\.\d)\)").expect("固定の正規表現");
    let last_3f = re_3f
        .captures(&d06_txt)
        .and_then(|c| c[1].parse::<f64>().ok());

    // Data07: "テストホースA(-0.1)"
    let d07_txt = item
        .select(&d07_sel)
        .next()
        .map(|el| clean_text(&el.text().collect::<String>()))
        .unwrap_or_default();
    let re_margin = Regex::new(r"\(([+-]?\d+\.\d)\)").expect("固定の正規表現");
    let margin = re_margin
        .captures(&d07_txt)
        .and_then(|c| c[1].parse::<f64>().ok());

    Some(PastRun {
        date,
        venue,
        race_name,
        grade,
        finish_rank,
        surface,
        distance,
        time_str,
        time_sec,
        track_cond,
        head_count,
        horse_num,
        popularity,
        jockey,
        carried_weight,
        passage,
        last_3f,
        margin,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HTML: &str = r#"<html><body>
        <div class="RaceName">東山S</div>
        <div class="RaceData01">15:05発走 /<span> 芝1400m</span> 右 外 C / <span class="Item03">良</span> <span class="Item05">/ 直線：中追風</span></div>
        <div class="RaceData02"><span>5回</span><span>京都</span><span>7日目</span><span>サラ系３歳以上</span><span>３勝クラス</span></div>
        <table id="sort_table">
          <tr class="HorseList">
            <td>1</td><td>1</td>
            <td class="Horse_Info">
              <div class="Horse01">テストサイアー</div>
              <div class="Horse02"><a href="https://db.netkeiba.com/horse/9000000001">テストホースA</a><span class="Mark">B</span></div>
              <div class="Horse03">テストダム</div><div class="Horse04">(テスト母父)</div>
              <div class="Horse05"><a href="https://db.netkeiba.com/trainer/result/recent/09001">美浦・テスト</a></div>
              <div class="Horse06"><span class="kyakusitu">先</span>中2週</div>
            </td>
            <td class="Jockey"><span class="Barei">牝3</span><a href="https://db.netkeiba.com/jockey/result/recent/09101">騎手A</a><span>55.0</span></td>
          </tr>
          <tr class="HorseList">
            <td>1</td><td>2</td>
            <td class="Horse_Info">
              <div class="Horse01">テストサイアー</div>
              <div class="Horse02"><a href="https://db.netkeiba.com/horse/9000000002">テストホースB</a></div>
              <div class="Horse03">テストダム</div><div class="Horse04">(テスト母父)</div>
              <div class="Horse05"><a href="https://db.netkeiba.com/trainer/result/recent/09002">美浦・テスト2</a></div>
              <div class="Horse06"><span class="kyakusitu">差</span>中3週</div>
            </td>
            <td class="Jockey"><span class="Barei">牡3</span><a href="https://db.netkeiba.com/jockey/result/recent/09102">騎手B</a><span>57.0</span></td>
          </tr>
        </table></body></html>"#;

    const URL: &str = "https://race.netkeiba.com/race/shutuba_past.html?race_id=202608050710";

    #[test]
    fn shutuba_past_extracts_class_text_blinker_and_trainer_id() {
        // 末尾の「/ 直線：中追風」に惑わされず、右外のコースを読む。全角「３勝クラス」・B の印・調教師 ID も読む
        let page = parse(HTML, "202608050710", URL).unwrap();
        let (info, entries) = (&page.info, &page.entries);
        assert_eq!(info.direction, "右");
        assert_eq!(info.surface, "芝");
        assert!(info.race_class_text.contains("３勝クラス"));
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].blinker, Some(true));
        assert_eq!(entries[0].trainer_id, "09001");
        assert_eq!(entries[1].blinker, Some(false));
        assert_eq!(entries[1].trainer_id, "09002");
        assert!(!info.provisional_umaban, "馬番が決まっていれば仮ではない");
    }

    #[test]
    fn provisional_umaban_is_flagged_when_numbers_are_empty() {
        // 枠順が決まる前: 馬番の欄が空 → 仮番号を振り、provisional_umaban を true にする
        let before = HTML
            .replace("<td>1</td><td>1</td>", "<td></td><td></td>")
            .replace("<td>1</td><td>2</td>", "<td></td><td></td>");
        let page = parse(&before, "202608050710", URL).unwrap();
        assert_eq!(
            page.entries.iter().map(|e| e.umaban).collect::<Vec<_>>(),
            vec![1, 2]
        );
        assert!(page.info.provisional_umaban);
    }

    #[test]
    fn scratched_rows_are_kept_and_flagged() {
        let html = HTML.replacen(
            r#"<tr class="HorseList">"#,
            r#"<tr class="HorseList Cancel">"#,
            1,
        );
        let page = parse(&html, "202608050710", URL).unwrap();
        assert_eq!(page.entries.len(), 2);
        assert!(page.entries[0].is_scratched);
        assert!(!page.entries[1].is_scratched);
        assert!(
            !page.info.provisional_umaban,
            "取消の馬は仮番号の判定に入れない"
        );
    }

    #[test]
    fn ages_of_ten_and_over_are_kept() {
        let html = HTML.replace("牝3", "牡10");
        let page = parse(&html, "202608050710", URL).unwrap();
        assert_eq!(page.entries[0].sex_age, "牡10");
    }

    #[test]
    fn missing_entry_table_is_a_parse_error() {
        let html = HTML.replace(r#"id="sort_table""#, r#"id="other""#);
        assert!(matches!(
            parse(&html, "202608050710", URL),
            Err(Error::Parse { .. })
        ));
    }

    #[test]
    fn running_style_is_inferred_when_missing() {
        let past = |passage: &str, heads: u32| PastRun {
            date: String::new(),
            venue: String::new(),
            race_name: String::new(),
            grade: None,
            finish_rank: None,
            surface: String::new(),
            distance: 0,
            time_str: String::new(),
            time_sec: None,
            track_cond: String::new(),
            head_count: Some(heads),
            horse_num: None,
            popularity: None,
            jockey: String::new(),
            carried_weight: None,
            passage: passage.to_string(),
            last_3f: None,
            margin: None,
        };
        assert_eq!(infer_running_style_from_past(&[past("1-1-1", 10)]), "逃");
        assert_eq!(infer_running_style_from_past(&[past("9-9-9", 10)]), "追");
        assert_eq!(infer_running_style_from_past(&[]), "先");
    }
}
