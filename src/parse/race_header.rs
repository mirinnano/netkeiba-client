//! 出馬表ページの見出しと条件欄から、レース情報を読む（出馬表の 2 つの版で共通）。

use super::common::{
    clean_text, detect_surface, is_jump_race, parse_grade_from_classes, parse_weather_from_classes,
    sel, venue_name_from_code, VENUE_NAMES,
};
use crate::error::{Error, Result};
use crate::types::RaceInfo;
use regex::Regex;
use scraper::Html;

/// 見出し（RaceName）か条件欄（RaceData01）が無いときは `Error::Parse`。
/// 開催場は、条件欄の文字か <title> の文字から探し、無ければレース ID の競馬場コードを使う。
pub(crate) fn parse_race_header(doc: &Html, race_id: &str, source_url: &str) -> Result<RaceInfo> {
    let page_title = doc
        .select(&sel("title"))
        .next()
        .map(|el| clean_text(&el.text().collect::<String>()))
        .unwrap_or_default();

    let re_date = Regex::new(r"(\d{4}年\d{1,2}月\d{1,2}日)").expect("固定の正規表現");
    let date_str = re_date
        .captures(&page_title)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| format!("{}年", race_id.get(0..4).unwrap_or("")));

    let racename_el = doc
        .select(&sel("div.RaceName, h1.RaceName"))
        .next()
        .ok_or_else(|| Error::Parse {
            what: "レース名（RaceName）が見つかりません".to_string(),
        })?;
    let raw_race_name = racename_el
        .text()
        .next()
        .map(clean_text)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| clean_text(&racename_el.text().collect::<String>()));
    let grade = parse_grade_from_classes(&racename_el.inner_html());

    let race_num = doc
        .select(&sel("span.RaceNum"))
        .next()
        .map(|el| clean_text(&el.text().collect::<String>()))
        .unwrap_or_else(|| {
            format!(
                "{}R",
                race_id.get(10..12).unwrap_or("").trim_start_matches('0')
            )
        });

    let d01_el = doc
        .select(&sel("div.RaceData01"))
        .next()
        .ok_or_else(|| Error::Parse {
            what: "レース条件（RaceData01）が見つかりません".to_string(),
        })?;
    let d01_txt = clean_text(&d01_el.text().collect::<String>());
    let d01_html = d01_el.inner_html();

    let re_time = Regex::new(r"(\d{1,2}:\d{2})").expect("固定の正規表現");
    let start_time = re_time
        .captures(&d01_txt)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| "--:--".to_string());

    let surface = if is_jump_race(&raw_race_name, grade.as_deref()) {
        "障".to_string()
    } else {
        detect_surface(&d01_txt)
    };

    let re_dist = Regex::new(r"(\d{3,4})m").expect("固定の正規表現");
    let distance = re_dist
        .captures(&d01_txt)
        .and_then(|c| c[1].parse::<u32>().ok())
        .unwrap_or(1600);

    // コース表記（例: "芝1400m 右 外 C"）だけを切り出す。
    // 末尾の "/ 直線：中追風"（風向き欄）に「直線」が含まれるため、必ず第 2 セグメントのみを参照する。
    let course_seg = d01_txt.split('/').nth(1).unwrap_or(&d01_txt);
    let direction = if course_seg.contains('左') {
        "左".to_string()
    } else if course_seg.contains('右') {
        "右".to_string()
    } else if course_seg.contains('直') {
        "直".to_string()
    } else {
        "右".to_string()
    };

    let weather = parse_weather_from_classes(&d01_html);
    let track_cond = if d01_txt.contains("不良") {
        "不".to_string()
    } else if d01_txt.contains("稍") {
        "稍".to_string()
    } else if d01_txt.contains("重") {
        "重".to_string()
    } else {
        // 「良」を含むときと、どれも無いときは "良"
        "良".to_string()
    };

    let d02_txt = doc
        .select(&sel("div.RaceData02"))
        .next()
        .map(|el| clean_text(&el.text().collect::<String>()))
        .unwrap_or_default();

    let venue = VENUE_NAMES
        .iter()
        .find(|v| d02_txt.contains(**v) || page_title.contains(**v))
        .map(|v| (*v).to_string())
        .or_else(|| {
            race_id
                .get(4..6)
                .and_then(venue_name_from_code)
                .map(str::to_string)
        })
        .ok_or_else(|| Error::Parse {
            what: "開催場を読めません".to_string(),
        })?;

    Ok(RaceInfo {
        race_id: race_id.to_string(),
        race_name: raw_race_name,
        race_num,
        date_str,
        venue,
        grade,
        start_time,
        surface,
        distance,
        direction,
        weather,
        track_cond,
        head_count: 0,
        is_finished: false,
        source_url: source_url.to_string(),
        race_class_text: d02_txt,
        provisional_umaban: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_race_name_is_a_parse_error() {
        let doc =
            Html::parse_document(r#"<div class="RaceData01">15:05発走 / 芝1400m 右 外 C</div>"#);
        let err = parse_race_header(&doc, "202608050710", "u").unwrap_err();
        assert!(matches!(err, Error::Parse { .. }), "got {err:?}");
    }

    #[test]
    fn unknown_venue_is_a_parse_error() {
        // 競馬場コード 99 は知らない。条件欄にも見出しにも競馬場名が無い
        let doc = Html::parse_document(
            r#"<html><head><title>テスト</title></head><body>
               <div class="RaceName">テスト</div><div class="RaceData01">15:05発走 / 芝1400m 右 外 C</div>
               <div class="RaceData02"><span>3回</span></div></body></html>"#,
        );
        let err = parse_race_header(&doc, "209999010101", "u").unwrap_err();
        assert!(matches!(err, Error::Parse { .. }), "got {err:?}");
    }
}
