//! 解析で共通に使う関数と定数。

use regex::Regex;
use scraper::{ElementRef, Selector};

/// 競馬場の名前（netkeiba の表記）。開催の名前や条件欄から、競馬場を探すのに使う。
pub(crate) const VENUE_NAMES: &[&str] = &[
    "札幌",
    "函館",
    "福島",
    "新潟",
    "東京",
    "中山",
    "中京",
    "京都",
    "阪神",
    "小倉",
    "門別",
    "帯広",
    "盛岡",
    "水沢",
    "浦和",
    "船橋",
    "大井",
    "川崎",
    "金沢",
    "笠松",
    "名古屋",
    "園田",
    "姫路",
    "高知",
    "佐賀",
];

/// 固定のセレクタを作る。引数はこのクレート内の定数だけなので、失敗するのは書き間違いのときだけ。
pub(crate) fn sel(css: &str) -> Selector {
    Selector::parse(css).expect("固定のセレクタ")
}

/// 連続する空白・改行・NBSP を 1 つの空白にまとめる。
pub(crate) fn clean_text(s: &str) -> String {
    s.replace('\u{a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// 競馬場コード（netkeiba の 2 桁）から名前。知らないコードは None。
pub fn venue_name_from_code(code: &str) -> Option<&'static str> {
    Some(match code {
        "01" => "札幌",
        "02" => "函館",
        "03" => "福島",
        "04" => "新潟",
        "05" => "東京",
        "06" => "中山",
        "07" => "中京",
        "08" => "京都",
        "09" => "阪神",
        "10" => "小倉",
        "30" => "門別",
        "35" => "盛岡",
        "36" => "水沢",
        "42" => "浦和",
        "43" => "船橋",
        "44" => "大井",
        "45" => "川崎",
        "46" => "金沢",
        "47" => "笠松",
        "48" => "名古屋",
        "50" => "園田",
        "51" => "姫路",
        "54" => "高知",
        "55" => "佐賀",
        _ => return None,
    })
}

/// グレードのアイコンの class から、グレードを読む。
pub(crate) fn parse_grade_from_classes(html_fragment: &str) -> Option<String> {
    if html_fragment.contains("Icon_GradeType1 ") || html_fragment.contains("Icon_GradeType1\"") {
        Some("GI".to_string())
    } else if html_fragment.contains("Icon_GradeType2 ")
        || html_fragment.contains("Icon_GradeType2\"")
    {
        Some("GII".to_string())
    } else if html_fragment.contains("Icon_GradeType3 ")
        || html_fragment.contains("Icon_GradeType3\"")
    {
        Some("GIII".to_string())
    } else if html_fragment.contains("Icon_GradeType10") {
        Some("J・GI".to_string())
    } else if html_fragment.contains("Icon_GradeType11") {
        Some("J・GII".to_string())
    } else if html_fragment.contains("Icon_GradeType12") {
        Some("J・GIII".to_string())
    } else if html_fragment.contains("Icon_GradeType15") {
        Some("L".to_string())
    } else if html_fragment.contains("Icon_GradeType5") {
        Some("OP".to_string())
    } else {
        None
    }
}

/// 天気のアイコンの class から、天気を読む。知らない場合は "晴"。
pub(crate) fn parse_weather_from_classes(html_fragment: &str) -> String {
    if html_fragment.contains("Weather01") {
        "晴".to_string()
    } else if html_fragment.contains("Weather02") {
        "曇".to_string()
    } else if html_fragment.contains("Weather03") {
        "雨".to_string()
    } else if html_fragment.contains("Weather04") {
        "小雨".to_string()
    } else if html_fragment.contains("Weather05") {
        "雪".to_string()
    } else if html_fragment.contains("Weather06") {
        "小雪".to_string()
    } else {
        "晴".to_string()
    }
}

/// コース文字列から馬場種別を判定する。
/// 障害戦は "障4100m 芝" や "障3170(芝 内-外)" のように「芝」も含むので、「障」を先に見る。
pub(crate) fn detect_surface(txt: &str) -> String {
    if txt.contains('障') {
        "障".to_string()
    } else if txt.contains('芝') {
        "芝".to_string()
    } else if txt.contains('ダ') {
        "ダ".to_string()
    } else {
        "芝".to_string()
    }
}

/// レース名やグレードから障害戦かを判定する。
/// 枠順確定前の障害戦は netkeiba でも "芝2750m" としか表示されないため、コース文字列だけでは判定できない。
pub(crate) fn is_jump_race(race_name: &str, grade: Option<&str>) -> bool {
    race_name.contains("障害")
        || race_name.contains("ジャンプ")
        || grade.map(|g| g.starts_with('J')).unwrap_or(false)
}

/// 過去走のレース名。<a> 直下のテキストだけを使い、グレードアイコンの <span> は除く。
pub(crate) fn race_name_from_link(el: ElementRef) -> String {
    let direct: String = el
        .children()
        .filter_map(|c| c.value().as_text().map(|t| t.to_string()))
        .collect();
    let name = clean_text(&direct);
    if name.is_empty() {
        clean_text(&el.text().collect::<String>())
    } else {
        name
    }
}

/// "2:01.1" や "59.0" のような走破タイムを秒にする。
pub(crate) fn parse_time_to_seconds(time_str: &str) -> Option<f64> {
    let re = Regex::new(r"(?:(\d+):)?(\d{1,2})\.(\d)").expect("固定の正規表現");
    let caps = re.captures(time_str)?;
    let mins: f64 = caps
        .get(1)
        .and_then(|m| m.as_str().parse().ok())
        .unwrap_or(0.0);
    let secs: f64 = caps.get(2)?.as_str().parse().ok()?;
    let tenths: f64 = caps.get(3)?.as_str().parse().ok()?;
    Some(mins * 60.0 + secs + tenths * 0.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use scraper::Html;

    #[test]
    fn jump_races_are_detected_before_turf() {
        // netkeiba の実際の表記（202306050710 中山大障害）
        assert_eq!(detect_surface("15:05発走 / 障4100m 芝 / 良"), "障");
        assert_eq!(detect_surface("障3170(芝 内-外) 3:38.7"), "障");
        assert_eq!(detect_surface("芝2400m 左 C / 良"), "芝");
        assert_eq!(detect_surface("ダ1800m"), "ダ");
        // 枠順確定前の障害戦は "芝2750m" としか出ない（202603030404 福島4R）
        assert!(is_jump_race("3歳以上障害未勝利", None));
        assert!(is_jump_race("東京ハイJ", Some("J・GII")));
        assert!(!is_jump_race("2歳未勝利", None));
        assert!(!is_jump_race("ジャパンC", Some("GI")));
    }

    #[test]
    fn race_name_excludes_grade_icon() {
        let html = Html::parse_fragment(
            r#"<div class="Data02"><a href="/race/1">毎日王冠 <span class="Icon_GradeType Icon_GradeType2">GII</span> </a></div>
               <div class="Data02"><a href="/race/2">中山大障害 <span class="Icon_GradeType Icon_GradeType10">JGI</span> </a></div>"#,
        );
        let s = sel("div.Data02 a");
        let names: Vec<String> = html.select(&s).map(race_name_from_link).collect();
        assert_eq!(names, vec!["毎日王冠", "中山大障害"]);
    }

    #[test]
    fn venue_codes_map_to_names_and_unknown_is_none() {
        assert_eq!(venue_name_from_code("05"), Some("東京"));
        assert_eq!(venue_name_from_code("55"), Some("佐賀"));
        assert_eq!(venue_name_from_code("99"), None);
    }

    #[test]
    fn time_strings_become_seconds() {
        assert_eq!(parse_time_to_seconds("2:01.1"), Some(121.1));
        assert_eq!(parse_time_to_seconds("59.0"), Some(59.0));
        assert_eq!(parse_time_to_seconds("--"), None);
    }
}
