//! 結果ページ（確定着順と払戻）を読む。

use super::common::{clean_text, sel};
use crate::types::{HorseEntry, OfficialPayoutItem, ResultPage, ResultRow};
use regex::Regex;
use scraper::{ElementRef, Html};

/// 結果ページから確定着順と払戻を読む。
///
/// 着順の行が無いとき（まだ確定していない）は `rows` が空になる。この関数はエラーを返さない。
/// 「空」を未確定として扱うかどうかは呼び出し側が決める。
pub fn parse_result_page(html: &str) -> ResultPage {
    let doc = Html::parse_document(html);
    ResultPage {
        rows: parse_result_rows(&doc),
        payouts: parse_payouts(&doc),
    }
}

/// 結果の表の各行から、着順が数字の行（確定した行）だけを読む。
///
/// 同着（dead heat）は、ページに書かれた着順のとおりに入る（同じ着順が 2 行になることがある）。
fn parse_result_rows(doc: &Html) -> Vec<ResultRow> {
    let tr_sel = sel("#All_Result_Table tr.HorseList, table.RaceTable01 tr.HorseList");
    let rank_sel = sel("td.Result_Num div.Rank, td.Result_Num");
    let umaban_sel = sel("td.Num.Txt_C div, td.Num.Txt_C");
    let time_sel = sel("td.Time span.RaceTime");
    let pop_sel = sel("td.Odds span.OddsPeople");
    // 単勝オッズのセル（td.Odds.Txt_R）。netkeiba は 10 倍未満だけ span.Odds_Ninki を付け、10 倍以上は class のない span に置く。
    // Odds_Ninki だけを読むと 10 倍以上の馬の確定オッズが全部抜けるので、セル全体を読む。
    // 人気は別のセル（td.Odds.Txt_C の span.OddsPeople）なので混ざらない。
    let odds_sel = sel("td.Odds.Txt_R");
    let bg_time_sel = sel("td.Time");
    let passage_sel = sel("td.PassageRate");

    let mut rows = Vec::new();
    for tr in doc.select(&tr_sel) {
        let rank_txt = tr
            .select(&rank_sel)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .unwrap_or_default();
        let Ok(rank) = rank_txt.parse::<u32>() else {
            continue;
        };

        let umaban = tr.select(&umaban_sel).find_map(|u_el| {
            clean_text(&u_el.text().collect::<String>())
                .parse::<u32>()
                .ok()
        });
        let Some(umaban) = umaban else { continue };

        let time = tr
            .select(&time_sel)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .filter(|s| !s.is_empty());

        let popularity = tr.select(&pop_sel).next().and_then(|el| {
            clean_text(&el.text().collect::<String>())
                .parse::<u32>()
                .ok()
        });

        let win_odds = tr.select(&odds_sel).next().and_then(|el| {
            clean_text(&el.text().collect::<String>())
                .parse::<f64>()
                .ok()
        });

        // 上がり 3F は 30.0 から 45.0 秒の数字のセルを読む（最後に見つかったものを使う）
        let mut last_3f = None;
        for t_el in tr.select(&bg_time_sel) {
            let txt = clean_text(&t_el.text().collect::<String>());
            if let Ok(v) = txt.parse::<f64>() {
                if (30.0..45.0).contains(&v) {
                    last_3f = Some(v);
                }
            }
        }

        let corner_last = tr
            .select(&passage_sel)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .and_then(|s| {
                s.split('-')
                    .filter(|x| !x.is_empty())
                    .next_back()
                    .and_then(|x| x.trim().parse::<u32>().ok())
            });

        rows.push(ResultRow {
            umaban,
            rank,
            time,
            last_3f,
            win_odds,
            popularity,
            corner_last,
        });
    }
    rows
}

/// 払戻の表（Payout_Detail_Table）を読む。組み合わせが無い券種や、払戻が読めないものは入れない。
fn parse_payouts(doc: &Html) -> Vec<OfficialPayoutItem> {
    let mut payouts = Vec::new();
    let payout_tr_sel = sel("table.Payout_Detail_Table tr");
    let th_sel = sel("th");
    let ul_sel = sel("td.Result ul");
    let li_span_sel = sel("li span");
    let li_sel = sel("li");
    let div_span_sel = sel("td.Result div span");
    let div_sel = sel("td.Result div");
    let pay_span_sel = sel("td.Payout span");
    let pay_td_sel = sel("td.Payout");
    let ninki_span_sel = sel("td.Ninki span");
    let re_digits = Regex::new(r"(\d+)").expect("固定の正規表現");
    let re_br = Regex::new(r"(?i)<br\s*/?>").expect("固定の正規表現");

    for tr in doc.select(&payout_tr_sel) {
        let bet_type = tr
            .select(&th_sel)
            .next()
            .map(|el| normalize_bet_type(&clean_text(&el.text().collect::<String>())))
            .unwrap_or_default();
        if bet_type.is_empty() {
            continue;
        }

        let combos = payout_combos(&tr, &ul_sel, &li_span_sel, &li_sel, &div_span_sel, &div_sel);

        // td.Payout は 1 つの <span> 内に <br> 区切り、または複数の <span> で並ぶ両形式に対応
        let mut pay_values: Vec<u32> = Vec::new();
        for pay_sp in tr.select(&pay_span_sel) {
            let raw_html = pay_sp.inner_html();
            for part in re_br.split(&raw_html) {
                let cleaned = part.replace(',', "");
                if let Some(caps) = re_digits.captures(&cleaned) {
                    if let Ok(yen) = caps[1].parse::<u32>() {
                        pay_values.push(yen);
                    }
                }
            }
        }
        if pay_values.is_empty() {
            if let Some(pay_td) = tr.select(&pay_td_sel).next() {
                let raw_html = pay_td.inner_html();
                for part in re_br.split(&raw_html) {
                    let cleaned = part.replace(',', "");
                    if let Some(caps) = re_digits.captures(&cleaned) {
                        if let Ok(yen) = caps[1].parse::<u32>() {
                            pay_values.push(yen);
                        }
                    }
                }
            }
        }

        let mut ninki_values: Vec<Option<u32>> = Vec::new();
        for sp in tr.select(&ninki_span_sel) {
            let txt = clean_text(&sp.text().collect::<String>()).replace(',', "");
            let p = re_digits
                .captures(&txt)
                .and_then(|c| c[1].parse::<u32>().ok());
            ninki_values.push(p);
        }

        for (i, combo) in combos.into_iter().enumerate() {
            // 返還は 100 円の払戻として扱う
            let payout_opt = pay_values
                .get(i)
                .copied()
                .or_else(|| (bet_type == "返還").then_some(100));
            if let Some(payout_yen) = payout_opt {
                let sep = if bet_type == "馬単" || bet_type == "3連単" {
                    " → "
                } else {
                    " - "
                };
                let combination_text = combo
                    .iter()
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(sep);
                let popularity = ninki_values.get(i).copied().flatten();
                payouts.push(OfficialPayoutItem {
                    bet_type: bet_type.clone(),
                    combination: combo,
                    combination_text,
                    payout_yen,
                    popularity,
                });
            }
        }
    }
    payouts
}

/// 払戻の行の組み合わせ（馬番の列）を読む。`ul` の形と、`div` の形の両方に対応する。
fn payout_combos(
    tr: &ElementRef,
    ul_sel: &scraper::Selector,
    li_span_sel: &scraper::Selector,
    li_sel: &scraper::Selector,
    div_span_sel: &scraper::Selector,
    div_sel: &scraper::Selector,
) -> Vec<Vec<u32>> {
    let mut combos: Vec<Vec<u32>> = Vec::new();
    let uls: Vec<_> = tr.select(ul_sel).collect();
    if !uls.is_empty() {
        for ul in uls {
            let mut c = Vec::new();
            for sp in ul.select(li_span_sel) {
                let t = clean_text(&sp.text().collect::<String>());
                if let Ok(n) = t.parse::<u32>() {
                    c.push(n);
                }
            }
            if c.is_empty() {
                for li in ul.select(li_sel) {
                    let t = clean_text(&li.text().collect::<String>());
                    if let Ok(n) = t.parse::<u32>() {
                        c.push(n);
                    }
                }
            }
            if !c.is_empty() {
                combos.push(c);
            }
        }
    } else {
        for sp in tr.select(div_span_sel) {
            let t = clean_text(&sp.text().collect::<String>());
            if let Ok(n) = t.parse::<u32>() {
                combos.push(vec![n]);
            }
        }
        if combos.is_empty() {
            for dv in tr.select(div_sel) {
                let t = clean_text(&dv.text().collect::<String>());
                if let Ok(n) = t.parse::<u32>() {
                    combos.push(vec![n]);
                }
            }
        }
    }
    combos
}

/// 券種名の表記ゆれ（全角数字「３連複」・余白など）を統一する。
pub fn normalize_bet_type(raw: &str) -> String {
    let s: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{3000}')
        .map(|c| match c {
            '０'..='９' => char::from_u32('0' as u32 + (c as u32 - '０' as u32)).unwrap_or(c),
            '三' => '3',
            _ => c,
        })
        .collect();
    match s.as_str() {
        "3連複" | "三連複" => "3連複".to_string(),
        "3連単" | "三連単" => "3連単".to_string(),
        _ => s,
    }
}

/// 確定着順を出走馬に書き込む。`fill_odds` が true なら、オッズ未取得の馬に確定オッズを補う。
pub fn apply_result_rows(entries: &mut [HorseEntry], rows: &[ResultRow], fill_odds: bool) {
    for row in rows {
        if let Some(entry) = entries.iter_mut().find(|e| e.umaban == row.umaban) {
            entry.actual_rank = Some(row.rank);
            if row.time.is_some() {
                entry.actual_time = row.time.clone();
            }
            if row.last_3f.is_some() {
                entry.actual_last_3f = row.last_3f;
            }
            if fill_odds {
                if entry.win_odds.is_none() && row.win_odds.is_some() {
                    entry.win_odds = row.win_odds;
                }
                if entry.popularity.is_none() && row.popularity.is_some() {
                    entry.popularity = row.popularity;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result_rows_read_win_odds_of_10_or_more() {
        // netkeiba の result.html と同じ形（10 倍未満は span.Odds_Ninki、10 倍以上は class のない span）
        let html = r#"<table class="RaceTable01"><tbody>
          <tr class="HorseList"><td class="Result_Num"><div class="Rank">1</div></td><td class="Num Txt_C"><div>8</div></td>
            <td class="Odds BgYellow Txt_C"><span class="OddsPeople">1</span></td><td class="Odds Txt_R"><span class="Odds_Ninki">4.0</span></td></tr>
          <tr class="HorseList"><td class="Result_Num"><div class="Rank">11</div></td><td class="Num Txt_C"><div>12</div></td>
            <td class="Odds Txt_C"><span class="OddsPeople">11</span></td><td class="Odds Txt_R"><span >100.2</span></td></tr>
        </tbody></table>"#;
        let rows = parse_result_rows(&Html::parse_document(html));
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].win_odds, rows[0].popularity), (Some(4.0), Some(1)));
        assert_eq!(
            (rows[1].win_odds, rows[1].popularity),
            (Some(100.2), Some(11))
        );
    }

    #[test]
    fn dead_heat_rows_are_kept_with_the_printed_rank() {
        // 同着: 1 着が 2 頭。ページの着順どおりに 2 行入り、どちらも落とさない
        let html = r#"<table class="RaceTable01"><tbody>
          <tr class="HorseList"><td class="Result_Num"><div class="Rank">1</div></td><td class="Num Txt_C"><div>3</div></td></tr>
          <tr class="HorseList"><td class="Result_Num"><div class="Rank">1</div></td><td class="Num Txt_C"><div>7</div></td></tr>
          <tr class="HorseList"><td class="Result_Num"><div class="Rank">3</div></td><td class="Num Txt_C"><div>9</div></td></tr>
        </tbody></table>"#;
        let rows = parse_result_rows(&Html::parse_document(html));
        let got: Vec<(u32, u32)> = rows.iter().map(|r| (r.rank, r.umaban)).collect();
        assert_eq!(got, vec![(1, 3), (1, 7), (3, 9)]);
    }

    #[test]
    fn payout_parser_reads_all_ticket_types_and_multi_span_payouts() {
        let html = r#"<html><body>
            <table id="All_Result_Table">
              <tr class="FirstDisplay HorseList"><td class="Result_Num"><div class="Rank">1</div></td><td class="Num Txt_C"><div>1</div></td></tr>
              <tr class="FirstDisplay HorseList"><td class="Result_Num"><div class="Rank">2</div></td><td class="Num Txt_C"><div>2</div></td></tr>
              <tr class="FirstDisplay HorseList"><td class="Result_Num"><div class="Rank">3</div></td><td class="Num Txt_C"><div>14</div></td></tr>
            </table>
            <table class="Payout_Detail_Table"><tbody>
              <tr class="Tansho"><th>単勝</th><td class="Result"><div><span>1</span></div></td><td class="Payout"><span>740円</span></td><td class="Ninki"><span>4人気</span></td></tr>
              <tr class="Fukusho"><th>複勝</th><td class="Result"><div><span>1</span></div><div><span>2</span></div><div><span>14</span></div></td>
                <td class="Payout"><span>280円</span><span>190円</span><span>170円</span></td>
                <td class="Ninki"><span>5人気</span><span>2人気</span><span>1人気</span></td></tr>
              <tr class="Fuku3"><th>３連複</th><td class="Result"><ul><li><span>1</span></li><li><span>2</span></li><li><span>14</span></li></ul></td>
                <td class="Payout"><span>4,730円</span></td><td class="Ninki"><span>9人気</span></td></tr>
              <tr class="Tan3"><th>3連単</th><td class="Result"><ul><li><span>1</span></li><li><span>2</span></li><li><span>14</span></li></ul></td>
                <td class="Payout"><span>24,610円</span></td><td class="Ninki"><span>49人気</span></td></tr>
            </tbody></table></body></html>"#;
        let page = parse_result_page(html);
        assert_eq!(page.rows.len(), 3);
        let payouts = page.payouts;
        let fuku: Vec<_> = payouts.iter().filter(|p| p.bet_type == "複勝").collect();
        assert_eq!(fuku.len(), 3, "複勝3頭すべて（複数spanでも）読めること");
        assert_eq!(fuku[2].combination, vec![14]);
        assert_eq!(fuku[2].payout_yen, 170);
        let trio = payouts
            .iter()
            .find(|p| p.bet_type == "3連複")
            .expect("全角３連複も3連複へ正規化");
        assert_eq!(trio.combination, vec![1, 2, 14]);
        assert_eq!(trio.payout_yen, 4730);
        assert_eq!(normalize_bet_type(" ３連単 "), "3連単");
    }

    #[test]
    fn unfinished_page_has_no_rows() {
        let page = parse_result_page("<html><body><div>未確定</div></body></html>");
        assert!(page.rows.is_empty() && page.payouts.is_empty());
    }
}
