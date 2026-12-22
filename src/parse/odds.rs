//! netkeiba のオッズ API（JSON）を読む。単勝・複勝と、組み合わせ馬券の各券種。

use crate::error::{Error, Result};
use crate::types::{combo_key, ComboPool, HorseEntry, WinPlaceOdd, WinPlaceOdds};
use serde_json::{Map, Value};
use std::collections::HashMap;

/// 応答の JSON を読む。JSON でなければ `Error::Decode`。
fn parse_json(text: &str, what: &str) -> Result<Value> {
    serde_json::from_str::<Value>(text).map_err(|source| Error::Decode {
        what: what.to_string(),
        source,
    })
}

/// `data.odds` の本体。無いか空のときは `NotYetPublished`（未発売の応答と、形が違う応答を区別できないため、どちらもエラーにする）。
fn odds_object<'a>(json: &'a Value, what: &str) -> Result<&'a Map<String, Value>> {
    json.get("data")
        .and_then(|d| d.get("odds"))
        .and_then(Value::as_object)
        .filter(|o| !o.is_empty())
        .ok_or_else(|| Error::NotYetPublished {
            what: what.to_string(),
        })
}

/// "01" のような、馬番を 2 桁ずつ並べたキーを馬番の列にする。ASCII でない・長さが違うときは None。
fn split_horses(key: &str, n: usize) -> Option<Vec<u32>> {
    if key.len() != n * 2 || !key.is_ascii() {
        return None;
    }
    (0..n)
        .map(|i| key.get(i * 2..i * 2 + 2)?.parse::<u32>().ok())
        .collect()
}

/// 配列の先頭（オッズ）を、カンマを除いて数にする。0 以下は None。
fn first_odds(arr: &[Value], index: usize) -> Option<f64> {
    arr.get(index)
        .and_then(Value::as_str)
        .and_then(|s| s.replace(',', "").parse::<f64>().ok())
        .filter(|&v| v > 0.0)
}

/// 単勝・複勝（券種 1 と 2）を読む。
///
/// `data.odds` が無いか、単勝・複勝の欄がすべて空のときは `Error::NotYetPublished`。
/// JSON として読めないときは `Error::Decode`。
pub fn parse_win_place(text: &str) -> Result<WinPlaceOdds> {
    let what = "単勝・複勝オッズ";
    let json = parse_json(text, what)?;
    let odds = odds_object(&json, what)?;

    let mut map: WinPlaceOdds = HashMap::new();
    if let Some(w_obj) = odds.get("1").and_then(Value::as_object) {
        for (k, arr_val) in w_obj {
            let (Ok(umaban), Some(arr)) = (k.parse::<u32>(), arr_val.as_array()) else {
                continue;
            };
            let pop = arr
                .get(2)
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<u32>().ok())
                .filter(|&p| p > 0);
            let entry: &mut WinPlaceOdd = map.entry(umaban).or_default();
            entry.win = first_odds(arr, 0);
            entry.popularity = pop;
        }
    }
    if let Some(p_obj) = odds.get("2").and_then(Value::as_object) {
        for (k, arr_val) in p_obj {
            let (Ok(umaban), Some(arr)) = (k.parse::<u32>(), arr_val.as_array()) else {
                continue;
            };
            let entry: &mut WinPlaceOdd = map.entry(umaban).or_default();
            entry.place_min = first_odds(arr, 0);
            entry.place_max = first_odds(arr, 1);
        }
    }

    if map.is_empty() {
        return Err(Error::NotYetPublished {
            what: what.to_string(),
        });
    }
    Ok(map)
}

/// 組み合わせ馬券の 1 券種を読む。キーは `ComboPool::ordered` に従って並べる。
///
/// `data.odds` が無いときは `Error::NotYetPublished`。その券種の欄が無いときは空の表を返す。
pub fn parse_combo_pool(text: &str, pool: ComboPool) -> Result<HashMap<String, f64>> {
    let what = "組み合わせ馬券のオッズ";
    let json = parse_json(text, what)?;
    let odds = odds_object(&json, what)?;

    let mut out = HashMap::new();
    let Some(obj) = odds
        .get(&pool.type_id().to_string())
        .and_then(Value::as_object)
    else {
        return Ok(out);
    };
    for (k, v) in obj {
        let Some(nums) = split_horses(k, pool.horses()) else {
            continue;
        };
        let Some(odds) = v.as_array().and_then(|a| first_odds(a, 0)) else {
            continue;
        };
        let key = if pool.ordered() {
            nums.iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join("-")
        } else {
            combo_key(&nums)
        };
        out.insert(key, odds);
    }
    Ok(out)
}

/// ワイドの上限オッズ（券種 5 の 2 番目の値）を読む。キーは昇順の馬番。
pub fn parse_wide_max(text: &str) -> Result<HashMap<String, f64>> {
    let what = "ワイドの上限オッズ";
    let json = parse_json(text, what)?;
    let odds = odds_object(&json, what)?;

    let mut out = HashMap::new();
    let Some(obj) = odds.get("5").and_then(Value::as_object) else {
        return Ok(out);
    };
    for (k, v) in obj {
        let Some(nums) = split_horses(k, 2) else {
            continue;
        };
        if let Some(hi) = v.as_array().and_then(|a| first_odds(a, 1)) {
            out.insert(combo_key(&nums), hi);
        }
    }
    Ok(out)
}

/// 単勝・複勝を出馬表の行へ書き込む。
///
/// 馬番が仮の番号のときは `odds_keys`（馬番 → オッズ API のキー）で読み替えてから探す。
/// 読めなかった値では上書きしない（既にある値は残す）。
pub fn apply_win_place(
    entries: &mut [HorseEntry],
    odds: &WinPlaceOdds,
    odds_keys: &HashMap<u32, u32>,
) {
    for entry in entries.iter_mut() {
        let key = odds_keys
            .get(&entry.umaban)
            .copied()
            .unwrap_or(entry.umaban);
        let Some(o) = odds.get(&key).or_else(|| odds.get(&entry.umaban)) else {
            continue;
        };
        if o.win.is_some() {
            entry.win_odds = o.win;
        }
        if o.place_min.is_some() {
            entry.place_odds_min = o.place_min;
        }
        if o.place_max.is_some() {
            entry.place_odds_max = o.place_max;
        }
        if o.popularity.is_some() {
            entry.popularity = o.popularity;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combo_odds_json_is_keyed_by_sorted_umaban() {
        let json = r#"{"status":"result","data":{"odds":{"7":{"010203":["7.4","0.0","4"],"010205":["1,205.2","0.0","1"],"0102":["1.0","0","1"]}}}}"#;
        let m = parse_combo_pool(json, ComboPool::Sanrenpuku).unwrap();
        assert_eq!(m.get("1-2-3"), Some(&7.4));
        assert_eq!(m.get("1-2-5"), Some(&1205.2));
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn ordered_pools_keep_finishing_order() {
        let json = r#"{"data":{"odds":{"8":{"030401":["50.0","0","1"]}}}}"#;
        let m = parse_combo_pool(json, ComboPool::Sanrentan).unwrap();
        assert_eq!(m.get("3-4-1"), Some(&50.0));
    }

    #[test]
    fn wide_upper_odds_are_read_from_second_value() {
        let json = r#"{"data":{"odds":{"5":{"0102":["2.1","3.4","1"]}}}}"#;
        assert_eq!(parse_wide_max(json).unwrap().get("1-2"), Some(&3.4));
    }

    #[test]
    fn non_ascii_key_does_not_panic() {
        // 4 バイトのキーで、文字の途中で切ろうとしても落ちない
        let json = r#"{"data":{"odds":{"5":{"1é2":["2.1","3.4"]}}}}"#;
        assert!(parse_wide_max(json).unwrap().is_empty());
    }

    #[test]
    fn win_place_json_reads_win_place_and_popularity() {
        let json = r#"{"status":"result","data":{"odds":{
            "1":{"01":["3.5","0","2"],"02":["12.0","0","5"]},
            "2":{"01":["1.5","2.0"],"02":["3.0","5.0"]}}}}"#;
        let m = parse_win_place(json).unwrap();
        let one = &m[&1];
        assert_eq!(
            (one.win, one.place_min, one.place_max, one.popularity),
            (Some(3.5), Some(1.5), Some(2.0), Some(2))
        );
        assert_eq!(m[&2].win, Some(12.0));
    }

    #[test]
    fn empty_or_missing_odds_is_not_yet_published() {
        // 未発売の応答の形は確認していない。空の欄と欄の無い応答を、どちらも「まだ公開されていない」として扱う。
        assert!(matches!(
            parse_win_place(r#"{"status":"NG","data":{"odds":{}}}"#),
            Err(Error::NotYetPublished { .. })
        ));
        assert!(matches!(
            parse_win_place(r#"{"status":"NG"}"#),
            Err(Error::NotYetPublished { .. })
        ));
        assert!(matches!(
            parse_combo_pool(r#"{"data":{"odds":{}}}"#, ComboPool::Umaren),
            Err(Error::NotYetPublished { .. })
        ));
    }

    #[test]
    fn invalid_json_is_a_decode_error() {
        assert!(matches!(
            parse_win_place("<html>"),
            Err(Error::Decode { .. })
        ));
    }

    #[test]
    fn provisional_umaban_uses_odds_key_map() {
        // 出馬表の馬番 3 は、オッズ API では "odds-1_07" のキー 7 で呼ばれる
        let json = r#"{"data":{"odds":{"1":{"07":["9.9","0","4"]}}}}"#;
        let odds = parse_win_place(json).unwrap();
        let mut entries = vec![entry(3)];
        let keys: HashMap<u32, u32> = [(3, 7)].into_iter().collect();
        apply_win_place(&mut entries, &odds, &keys);
        assert_eq!(entries[0].win_odds, Some(9.9));
        assert_eq!(entries[0].popularity, Some(4));
    }

    fn entry(umaban: u32) -> HorseEntry {
        HorseEntry {
            waku: 1,
            umaban,
            horse_id: String::new(),
            horse_name: String::new(),
            sex_age: String::new(),
            carried_weight: 56.0,
            jockey_name: String::new(),
            jockey_id: String::new(),
            trainer_name: String::new(),
            trainer_id: String::new(),
            blinker: None,
            sire: String::new(),
            dam: String::new(),
            broodmare_sire: String::new(),
            running_style: String::new(),
            interval_text: String::new(),
            body_weight: None,
            weight_diff: None,
            win_odds: None,
            place_odds_min: None,
            place_odds_max: None,
            popularity: None,
            is_scratched: false,
            past_runs: Vec::new(),
            actual_rank: None,
            actual_time: None,
            actual_last_3f: None,
        }
    }
}
