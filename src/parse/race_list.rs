//! 1 日のレース一覧（競馬場ごと）を読む。

use super::common::{
    clean_text, detect_surface, is_jump_race, parse_grade_from_classes, parse_weather_from_classes,
    sel, VENUE_NAMES,
};
use crate::error::{Error, Result};
use crate::types::{Organizer, RaceSummary, VenueRaces};
use regex::Regex;
use scraper::Html;

/// 1 日のレース一覧を読む。競馬場の欄（dl.RaceList_DataList）が 1 つも無いときは `Error::Parse`。
/// レースが無い競馬場は一覧に入れない。
pub fn parse_race_list(html: &str, organizer: Organizer) -> Result<Vec<VenueRaces>> {
    let doc = Html::parse_fragment(html);
    let dls: Vec<_> = doc.select(&sel("dl.RaceList_DataList")).collect();
    if dls.is_empty() {
        return Err(Error::Parse {
            what: "レース一覧（dl.RaceList_DataList）が見つかりません".to_string(),
        });
    }

    let title_sel = sel("p.RaceList_DataTitle");
    let shiba_sel = sel("span.Shiba");
    let da_sel = sel("span.Da");
    let li_sel = sel("li.RaceList_DataItem");
    let a_sel = sel("a");
    let num_sel = sel("div.Race_Num");
    let item_title_sel = sel("span.ItemTitle");
    let time_sel = sel("span.RaceList_Itemtime");
    let long_sel = sel("span.RaceList_ItemLong");
    let count_sel = sel("span.RaceList_Itemnumber");

    let re_race_id = Regex::new(r"race_id=([0-9]{12})").expect("固定の正規表現");
    let re_dist = Regex::new(r"(\d{3,4})").expect("固定の正規表現");
    let re_count = Regex::new(r"(\d+)").expect("固定の正規表現");

    let mut venues = Vec::new();
    for dl in dls {
        let venue_name = dl
            .select(&title_sel)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .unwrap_or_else(|| "開催競馬場".to_string());

        let short_venue = VENUE_NAMES
            .iter()
            .find(|v| venue_name.contains(**v))
            .map(|v| (*v).to_string())
            .unwrap_or_else(|| {
                if organizer == Organizer::Nar {
                    "地方".to_string()
                } else {
                    "中央".to_string()
                }
            });

        let weather = parse_weather_from_classes(&dl.inner_html());
        let turf_cond = dl
            .select(&shiba_sel)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .unwrap_or_default();
        let dirt_cond = dl
            .select(&da_sel)
            .next()
            .map(|el| clean_text(&el.text().collect::<String>()))
            .unwrap_or_default();

        let mut races = Vec::new();
        for li in dl.select(&li_sel) {
            let race_id = li
                .select(&a_sel)
                .filter_map(|a| a.value().attr("href"))
                .find_map(|href| re_race_id.captures(href).map(|c| c[1].to_string()));
            let Some(race_id) = race_id else { continue };

            let race_num = li
                .select(&num_sel)
                .next()
                .map(|el| clean_text(&el.text().collect::<String>()))
                .unwrap_or_else(|| format!("{}R", &race_id[10..12]));

            let title = li
                .select(&item_title_sel)
                .next()
                .map(|el| clean_text(&el.text().collect::<String>()))
                .unwrap_or_else(|| "レース".to_string());

            let grade = parse_grade_from_classes(&li.inner_html());

            let start_time = li
                .select(&time_sel)
                .next()
                .map(|el| clean_text(&el.text().collect::<String>()))
                .unwrap_or_default();

            let long_txt = li
                .select(&long_sel)
                .next()
                .map(|el| clean_text(&el.text().collect::<String>()))
                .unwrap_or_default();

            let surface = if is_jump_race(&title, grade.as_deref()) {
                "障".to_string()
            } else {
                detect_surface(&long_txt)
            };

            let distance = re_dist
                .captures(&long_txt)
                .and_then(|c| c[1].parse::<u32>().ok())
                .unwrap_or(1600);

            let count_txt = li
                .select(&count_sel)
                .next()
                .map(|el| clean_text(&el.text().collect::<String>()))
                .unwrap_or_default();
            let head_count = re_count
                .captures(&count_txt)
                .and_then(|c| c[1].parse::<u32>().ok())
                .unwrap_or(0);

            races.push(RaceSummary {
                race_id,
                race_num,
                title,
                grade,
                start_time,
                surface,
                distance,
                head_count,
            });
        }

        if !races.is_empty() {
            venues.push(VenueRaces {
                venue_name,
                short_venue,
                weather,
                turf_cond,
                dirt_cond,
                races,
            });
        }
    }

    Ok(venues)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HTML: &str = r#"<dl class="RaceList_DataList"><dt><p class="RaceList_DataTitle">5回 東京 2日目</p>
        <span class="Shiba">良</span><span class="Da">稍重</span></dt>
        <dd><ul>
          <li class="RaceList_DataItem"><a href="/race/shutuba.html?race_id=202605010101">
            <div class="Race_Num">1R</div><span class="ItemTitle">テスト特別</span>
            <span class="RaceList_Itemtime">10:05</span><span class="RaceList_ItemLong">芝1600m</span>
            <span class="RaceList_Itemnumber">16頭</span></a></li>
          <li class="RaceList_DataItem"><a href="/race/shutuba.html?race_id=202605010102">
            <div class="Race_Num">2R</div><span class="ItemTitle">テスト障害</span>
            <span class="RaceList_Itemtime">10:35</span><span class="RaceList_ItemLong">芝2750m</span>
            <span class="RaceList_Itemnumber">8頭</span></a></li>
        </ul></dd></dl>"#;

    #[test]
    fn venue_and_races_are_read() {
        let venues = parse_race_list(HTML, Organizer::Jra).unwrap();
        assert_eq!(venues.len(), 1);
        let v = &venues[0];
        assert_eq!(v.venue_name, "5回 東京 2日目");
        assert_eq!(v.short_venue, "東京");
        assert_eq!((v.turf_cond.as_str(), v.dirt_cond.as_str()), ("良", "稍重"));
        assert_eq!(v.races.len(), 2);
        assert_eq!(v.races[0].race_id, "202605010101");
        assert_eq!(v.races[0].race_num, "1R");
        assert_eq!(
            (v.races[0].surface.as_str(), v.races[0].distance),
            ("芝", 1600)
        );
        assert_eq!(v.races[0].head_count, 16);
        // 「障害」の名前は、コースが芝2750mでも障害として扱う（枠順確定前の表記）
        assert_eq!(v.races[1].surface, "障");
    }

    #[test]
    fn unknown_venue_name_falls_back_by_organizer() {
        let html = HTML.replace("東京", "テスト");
        assert_eq!(
            parse_race_list(&html, Organizer::Jra).unwrap()[0].short_venue,
            "中央"
        );
        assert_eq!(
            parse_race_list(&html, Organizer::Nar).unwrap()[0].short_venue,
            "地方"
        );
    }

    #[test]
    fn missing_race_list_is_a_parse_error() {
        let err = parse_race_list("<html><body>保守中</body></html>", Organizer::Jra).unwrap_err();
        assert!(matches!(err, Error::Parse { .. }), "got {err:?}");
    }
}
