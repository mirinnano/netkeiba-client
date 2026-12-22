//! レース ID と、レース URL からの取り出し。

use crate::error::{Error, Result};
use crate::types::{Organizer, RaceId};
use regex::Regex;

/// レース ID（12 桁）か netkeiba のレース URL から、ID と主催を読む。
///
/// 主催は、URL に nar.netkeiba.com があるか、競馬場コードが 30 以上なら地方競馬（NAR）とする。
/// 数字は ASCII の 0 から 9 だけを数える（全角数字は使わない）。
pub fn parse_race_id(input: &str) -> Result<RaceId> {
    let re = Regex::new(r"[0-9]{12}").expect("固定の正規表現");
    let trimmed = input.trim();
    let id = re
        .find(trimmed)
        .map(|m| m.as_str().to_string())
        .ok_or_else(|| {
            Error::InvalidInput(format!(
                "12 桁のレース ID か出馬表の URL を指定してください: {trimmed}"
            ))
        })?;
    let venue_code: u32 = id.get(4..6).and_then(|c| c.parse().ok()).unwrap_or(5);
    let organizer = if input.contains("nar.netkeiba.com") || venue_code >= 30 {
        Organizer::Nar
    } else {
        Organizer::Jra
    };
    Ok(RaceId { id, organizer })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_and_url_forms_are_read() {
        let r = parse_race_id("202305050812").unwrap();
        assert_eq!(
            (r.id.as_str(), r.organizer),
            ("202305050812", Organizer::Jra)
        );
        let r =
            parse_race_id("https://race.netkeiba.com/race/shutuba.html?race_id=202305050812&rf=x")
                .unwrap();
        assert_eq!(r.id, "202305050812");
        assert_eq!(r.organizer, Organizer::Jra);
    }

    #[test]
    fn local_races_are_detected_by_host_or_venue_code() {
        let r = parse_race_id("https://nar.netkeiba.com/race/shutuba.html?race_id=202344010101")
            .unwrap();
        assert_eq!(r.organizer, Organizer::Nar);
        // 競馬場コード 45（川崎）は、URL が無くても地方
        assert_eq!(
            parse_race_id("202645010101").unwrap().organizer,
            Organizer::Nar
        );
    }

    #[test]
    fn invalid_input_is_an_error() {
        assert!(matches!(parse_race_id("abc"), Err(Error::InvalidInput(_))));
        assert!(matches!(
            parse_race_id("20230505081"),
            Err(Error::InvalidInput(_))
        ));
        // 全角数字は 12 桁として数えない（バイト位置の切り出しで panic しないため）
        assert!(matches!(
            parse_race_id("２０２３０５０５０８１２"),
            Err(Error::InvalidInput(_))
        ));
    }
}
