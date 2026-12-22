//! 公開する型。値はすべて netkeiba のページか API の応答から読んだものだけを持つ。
//! 予想や買い目など、アプリ固有の値は含まない。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// 主催。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Organizer {
    /// 中央競馬（JRA）
    Jra,
    /// 地方競馬（NAR）
    Nar,
}

/// 12 桁のレース ID と主催。`parse_race_id` で作る。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaceId {
    pub id: String,
    pub organizer: Organizer,
}

/// 開催日カレンダーの 1 日分。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KaisaiDate {
    /// "20261108" 形式
    pub date: String,
    /// "11月8日(日)" など
    pub label: String,
    pub is_saturday: bool,
    pub is_sunday: bool,
}

/// 開催日カレンダー。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KaisaiCalendar {
    /// 指定された日付。指定が無ければ開催中の日、それも無ければ直近の週末
    pub current_target: String,
    pub prev_date: Option<String>,
    pub next_date: Option<String>,
    pub dates: Vec<KaisaiDate>,
}

/// 一覧に出るレース 1 件。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaceSummary {
    pub race_id: String,
    /// "11R"
    pub race_num: String,
    pub title: String,
    /// "GI", "GII", "GIII", "OP" など
    pub grade: Option<String>,
    /// "15:35"
    pub start_time: String,
    /// "芝" | "ダ" | "障"
    pub surface: String,
    pub distance: u32,
    pub head_count: u32,
}

/// 競馬場 1 つ分（その日の開催）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VenueRaces {
    /// "5回 東京 2日目"
    pub venue_name: String,
    /// "東京"（見つからないときは "中央" か "地方"）
    pub short_venue: String,
    pub weather: String,
    pub turf_cond: String,
    pub dirt_cond: String,
    pub races: Vec<RaceSummary>,
}

/// 過去走 1 走分（出馬表の過去 5 走）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PastRun {
    /// "2023.10.15"
    pub date: String,
    pub venue: String,
    pub race_name: String,
    /// グレードアイコンから読む（無ければ None）
    pub grade: Option<String>,
    pub finish_rank: Option<u32>,
    pub surface: String,
    pub distance: u32,
    /// "2:01.1"
    pub time_str: String,
    /// 121.1
    pub time_sec: Option<f64>,
    pub track_cond: String,
    pub head_count: Option<u32>,
    pub horse_num: Option<u32>,
    pub popularity: Option<u32>,
    pub jockey: String,
    pub carried_weight: Option<f64>,
    /// "6-7-7-3"
    pub passage: String,
    pub last_3f: Option<f64>,
    /// 着差（負なら 0.1 秒差で勝ったなど、符号はページの表記どおり）
    pub margin: Option<f64>,
}

/// 出走馬 1 頭分。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HorseEntry {
    pub waku: u32,
    pub umaban: u32,
    pub horse_id: String,
    pub horse_name: String,
    /// "牝3"
    pub sex_age: String,
    /// 斤量。読めないときは 56.0
    pub carried_weight: f64,
    pub jockey_name: String,
    pub jockey_id: String,
    pub trainer_name: String,
    /// 調教師コード（例: "01175"）
    #[serde(default)]
    pub trainer_id: String,
    /// ブリンカー着用の有無（出馬表に印が無いときは None）
    #[serde(default)]
    pub blinker: Option<bool>,
    /// 父
    pub sire: String,
    /// 母
    pub dam: String,
    /// 母父
    pub broodmare_sire: String,
    /// "逃", "先", "差", "追" など（表に無ければ過去走から推定）
    pub running_style: String,
    /// "中5週" など
    pub interval_text: String,
    pub body_weight: Option<u32>,
    pub weight_diff: Option<i32>,
    /// 単勝オッズ（出馬表のインライン表示、またはオッズ API から）
    pub win_odds: Option<f64>,
    pub place_odds_min: Option<f64>,
    pub place_odds_max: Option<f64>,
    pub popularity: Option<u32>,
    /// 取消・競走除外
    pub is_scratched: bool,
    pub past_runs: Vec<PastRun>,
    /// 確定着順（結果ページがあるとき）
    pub actual_rank: Option<u32>,
    /// 確定タイム（"2:01.1" など）
    pub actual_time: Option<String>,
    pub actual_last_3f: Option<f64>,
}

/// レース 1 本の情報（出馬表・結果の見出しと条件欄から）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaceInfo {
    pub race_id: String,
    pub race_name: String,
    /// "11R"
    pub race_num: String,
    /// "2026年11月8日" 形式
    pub date_str: String,
    pub venue: String,
    pub grade: Option<String>,
    /// "15:35"。読めなければ "--:--"
    pub start_time: String,
    /// "芝" | "ダ" | "障"
    pub surface: String,
    pub distance: u32,
    /// "右" | "左" | "直"
    pub direction: String,
    pub weather: String,
    /// "良" | "稍" | "重" | "不"
    pub track_cond: String,
    /// 取消・除外を除いた頭数（取得後に数える）
    pub head_count: u32,
    /// 結果が確定しているか
    pub is_finished: bool,
    /// 読んだページの URL
    pub source_url: String,
    /// 競走条件の文字列（例: "5回 京都 7日目 サラ系３歳以上 ３勝クラス ..."）
    #[serde(default)]
    pub race_class_text: String,
    /// 枠順が未確定で、馬番が仮の番号のとき true
    #[serde(default)]
    pub provisional_umaban: bool,
}

/// 確定の払戻 1 点。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfficialPayoutItem {
    /// "単勝", "複勝", "馬連", "ワイド", "馬単", "3連複", "3連単" など
    pub bet_type: String,
    /// 馬番。馬単・3連単は着順どおり、馬連・ワイド・3連複は昇順（ページの並び）
    pub combination: Vec<u32>,
    /// "1 - 2"（馬単・3連単は "1 → 2"）
    pub combination_text: String,
    /// 100 円あたりの払戻（円）
    pub payout_yen: u32,
    pub popularity: Option<u32>,
}

/// 確定着順の 1 頭分（結果ページから）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultRow {
    pub umaban: u32,
    pub rank: u32,
    pub time: Option<String>,
    pub last_3f: Option<f64>,
    pub win_odds: Option<f64>,
    pub popularity: Option<u32>,
    /// 最後のコーナーの通過順位
    pub corner_last: Option<u32>,
}

/// 組み合わせ馬券の券種（odds API の type 番号は 4 から 8）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ComboPool {
    /// 馬連（type 4）
    Umaren,
    /// ワイド（type 5）
    Wide,
    /// 馬単（type 6、着順どおり）
    Umatan,
    /// 3連複（type 7）
    Sanrenpuku,
    /// 3連単（type 8、着順どおり）
    Sanrentan,
}

impl ComboPool {
    /// odds API の券種番号。
    pub fn type_id(self) -> u8 {
        match self {
            Self::Umaren => 4,
            Self::Wide => 5,
            Self::Umatan => 6,
            Self::Sanrenpuku => 7,
            Self::Sanrentan => 8,
        }
    }

    /// 組み合わせる馬番の数。
    pub fn horses(self) -> usize {
        match self {
            Self::Umaren | Self::Wide | Self::Umatan => 2,
            Self::Sanrenpuku | Self::Sanrentan => 3,
        }
    }

    /// 着順に意味がある券種か（馬単・3連単）。キーを並べ替えない。
    pub fn ordered(self) -> bool {
        matches!(self, Self::Umatan | Self::Sanrentan)
    }
}

/// 単勝・複勝 1 頭分。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WinPlaceOdd {
    pub win: Option<f64>,
    pub place_min: Option<f64>,
    pub place_max: Option<f64>,
    pub popularity: Option<u32>,
}

/// 単勝・複勝オッズ。キーは馬番。
pub type WinPlaceOdds = HashMap<u32, WinPlaceOdd>;

/// 組み合わせ馬券のオッズ。キーは馬番を "-" でつないだもの。
///
/// 馬連・ワイド・3連複は馬番を昇順にそろえる（例: "1-2-3"）。
/// 馬単・3連単は着順どおり（例: "3-1-7"）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ComboOdds {
    pub umaren: HashMap<String, f64>,
    /// ワイドの下限オッズ
    pub wide: HashMap<String, f64>,
    /// ワイドの上限オッズ（ページにあるときだけ）
    pub wide_max: HashMap<String, f64>,
    pub sanrenpuku: HashMap<String, f64>,
    pub umatan: HashMap<String, f64>,
    pub sanrentan: HashMap<String, f64>,
}

/// 馬番の並びを、キーの形にする。
pub fn combo_key(horses: &[u32]) -> String {
    let mut h = horses.to_vec();
    h.sort_unstable();
    h.iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join("-")
}

/// オッズの状態。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OddsStatus {
    /// このクライアントはオッズを取りに行かない（地方競馬）
    NotApplicable,
    /// まだ公開されていない（未発売など）
    NotOnSale,
    /// オッズを読めた
    Available,
}

/// `Client::race` の結果。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaceDetail {
    pub info: RaceInfo,
    pub entries: Vec<HorseEntry>,
    /// 結果が確定しているときの払戻（未確定なら空）
    pub payouts: Vec<OfficialPayoutItem>,
    /// 組み合わせオッズ（取れなかったときは空）
    pub combo_odds: ComboOdds,
    /// オッズの状態
    pub odds: OddsStatus,
}

/// `Client::race_result` の結果。確定しているときだけ作られる。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RaceResult {
    pub rows: Vec<ResultRow>,
    pub payouts: Vec<OfficialPayoutItem>,
}

/// 出馬表 1 ページを読んだ結果（解析の中間の型）。
#[derive(Debug, Clone)]
pub struct ShutubaPage {
    pub info: RaceInfo,
    pub entries: Vec<HorseEntry>,
    /// オッズ API のキー（odds-1_XX の XX）を、馬番から引けるようにしたもの
    pub odds_keys: HashMap<u32, u32>,
}

/// 結果ページを読んだ結果（解析の中間の型）。着順が無ければ未確定。
#[derive(Debug, Clone, Default)]
pub struct ResultPage {
    pub rows: Vec<ResultRow>,
    pub payouts: Vec<OfficialPayoutItem>,
}
