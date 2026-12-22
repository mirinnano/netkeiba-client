//! 開催日カレンダー（前後の日付と、開催日の一覧）を読む。

use super::common::{clean_text, sel};
use crate::error::{Error, Result};
use crate::types::{KaisaiCalendar, KaisaiDate, Organizer};
use scraper::Html;

/// 開催日カレンダーを読む。
///
/// `requested` は呼び出し側が指定した日付（空でないもの）。指定が無いときは、
/// 開催中の日（Active の印）、それも無ければ JRA は直近の週末、NAR は最後の日を選ぶ。
/// 日付の一覧（#date_list_sub）が無いときは `Error::Parse`。
pub fn parse_kaisai_calendar(
    html: &str,
    organizer: Organizer,
    requested: Option<&str>,
) -> Result<KaisaiCalendar> {
    let doc = Html::parse_fragment(html);
    let prev_date = doc
        .select(&sel("#prevBtn"))
        .next()
        .and_then(|el| el.value().attr("date"))
        .map(str::to_string);
    let next_date = doc
        .select(&sel("#nextBtn"))
        .next()
        .and_then(|el| el.value().attr("date"))
        .map(str::to_string);

    let li_sel = sel("#date_list_sub li");
    let a_sel = sel("a");
    let mut dates = Vec::new();
    let mut active: Option<String> = None;

    for li in doc.select(&li_sel) {
        let Some(date_attr) = li.value().attr("date") else {
            continue;
        };
        if li
            .value()
            .attr("class")
            .is_some_and(|c| c.contains("Active"))
        {
            active = Some(date_attr.to_string());
        }
        let label = li
            .select(&a_sel)
            .next()
            .map(|a| {
                a.value()
                    .attr("title")
                    .map(str::to_string)
                    .unwrap_or_else(|| clean_text(&a.text().collect::<String>()))
            })
            .unwrap_or_else(|| date_attr.to_string());
        let inner = li.inner_html();
        let is_saturday = inner.contains("Sat") || label.contains("(土)");
        let is_sunday = inner.contains("Sun") || label.contains("(日)");
        dates.push(KaisaiDate {
            date: date_attr.to_string(),
            label,
            is_saturday,
            is_sunday,
        });
    }

    if dates.is_empty() {
        return Err(Error::Parse {
            what: "開催日の一覧（#date_list_sub）が見つかりません".to_string(),
        });
    }

    let len = dates.len();
    let fallback = if organizer == Organizer::Jra && len >= 3 {
        // 2 週先ではなく、今週末の土曜・日曜のほうを選ぶ
        dates[len - 2].date.clone()
    } else {
        dates[len - 1].date.clone()
    };
    let current_target = requested
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or(active)
        .unwrap_or(fallback);

    Ok(KaisaiCalendar {
        current_target,
        prev_date,
        next_date,
        dates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HTML: &str = r#"<div id="prevBtn" date="20261101"></div>
      <div id="nextBtn" date="20261115"></div>
      <ul id="date_list_sub">
        <li date="20261107"><a title="11月7日(土)">11/7</a><span class="Sat"></span></li>
        <li date="20261108" class="Active"><a title="11月8日(日)">11/8</a><span class="Sun"></span></li>
        <li date="20261114"><a>11月14日(土)</a></li>
      </ul>"#;

    #[test]
    fn active_date_and_labels_are_read() {
        let cal = parse_kaisai_calendar(HTML, Organizer::Jra, None).unwrap();
        assert_eq!(cal.current_target, "20261108");
        assert_eq!(cal.prev_date.as_deref(), Some("20261101"));
        assert_eq!(cal.next_date.as_deref(), Some("20261115"));
        assert_eq!(cal.dates.len(), 3);
        assert_eq!(cal.dates[0].label, "11月7日(土)");
        assert!(cal.dates[0].is_saturday && !cal.dates[0].is_sunday);
        assert!(cal.dates[1].is_sunday);
        assert_eq!(cal.dates[2].label, "11月14日(土)");
    }

    #[test]
    fn requested_date_wins_over_active() {
        let cal = parse_kaisai_calendar(HTML, Organizer::Jra, Some("20261114")).unwrap();
        assert_eq!(cal.current_target, "20261114");
    }

    #[test]
    fn no_active_and_no_request_uses_weekend_or_last() {
        let no_active = HTML.replace(r#" class="Active""#, "");
        let jra = parse_kaisai_calendar(&no_active, Organizer::Jra, None).unwrap();
        assert_eq!(
            jra.current_target, "20261108",
            "JRA: 3 件以上なら後ろから 2 番目"
        );
        let nar = parse_kaisai_calendar(&no_active, Organizer::Nar, None).unwrap();
        assert_eq!(nar.current_target, "20261114", "NAR: 最後の日");
    }

    #[test]
    fn missing_date_list_is_a_parse_error() {
        let err = parse_kaisai_calendar("<html><body>保守中</body></html>", Organizer::Jra, None)
            .unwrap_err();
        assert!(matches!(err, Error::Parse { .. }), "got {err:?}");
    }
}
