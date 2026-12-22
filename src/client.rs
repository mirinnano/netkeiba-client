//! HTTP での取得。リクエストの間隔はここで守る。

use crate::cache::PageCache;
use crate::error::{Error, Result};
use crate::parse;
use crate::types::{
    ComboOdds, ComboPool, KaisaiCalendar, OddsStatus, Organizer, RaceDetail, RaceResult,
    ResultPage, ShutubaPage, VenueRaces, WinPlaceOdds,
};
use encoding_rs::EUC_JP;
use reqwest::header::ACCEPT_LANGUAGE;
use reqwest::StatusCode;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::Instant;

/// 既定の User-Agent。ブラウザのものを名乗らず、このクレートの名前と版を書く。
pub const DEFAULT_USER_AGENT: &str =
    concat!(env!("CARGO_PKG_NAME"), "/", env!("CARGO_PKG_VERSION"));

const DEFAULT_JRA_BASE: &str = "https://race.netkeiba.com";
const DEFAULT_NAR_BASE: &str = "https://nar.netkeiba.com";
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20);
const DEFAULT_MIN_INTERVAL: Duration = Duration::from_secs(1);
const DEFAULT_COOL_DOWN: Duration = Duration::from_secs(600);

/// [`Client`] の設定を組み立てる。
#[derive(Debug, Clone)]
pub struct ClientBuilder {
    user_agent: String,
    timeout: Duration,
    min_interval: Duration,
    cool_down: Duration,
    cache: Option<PageCache>,
    jra_base: String,
    nar_base: String,
}

impl Default for ClientBuilder {
    fn default() -> Self {
        Self {
            user_agent: DEFAULT_USER_AGENT.to_string(),
            timeout: DEFAULT_TIMEOUT,
            min_interval: DEFAULT_MIN_INTERVAL,
            cool_down: DEFAULT_COOL_DOWN,
            cache: None,
            jra_base: DEFAULT_JRA_BASE.to_string(),
            nar_base: DEFAULT_NAR_BASE.to_string(),
        }
    }
}

impl ClientBuilder {
    /// User-Agent を変える。既定は "netkeiba-client/0.1.0"。
    pub fn user_agent(mut self, ua: impl Into<String>) -> Self {
        self.user_agent = ua.into();
        self
    }

    /// 1 回のリクエストの制限時間。既定は 20 秒。
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// リクエストの開始時刻の最小間隔。既定は 1 秒。
    ///
    /// 同じ [`Client`] のクローンや同時の呼び出しも、この間隔を共有する。
    pub fn min_interval(mut self, interval: Duration) -> Self {
        self.min_interval = interval;
        self
    }

    /// 断られた（403・429）あと、送るのを止める時間。既定は 10 分。
    ///
    /// その間の呼び出しは、通信せずに `Error::CoolingDown` を返す。
    pub fn cool_down(mut self, duration: Duration) -> Self {
        self.cool_down = duration;
        self
    }

    /// 取ったページを `dir` に保存し、`ttl` のあいだは通信せずに使い回す。既定では保存しない。
    ///
    /// 保存したページは私的に使う範囲にとどめ、公開しないこと。
    pub fn cache(mut self, dir: impl Into<PathBuf>, ttl: Duration) -> Self {
        self.cache = Some(PageCache {
            dir: dir.into(),
            ttl,
        });
        self
    }

    /// 中央競馬のホスト（既定: `https://race.netkeiba.com`）。テストで手元のサーバーに向けるときに使う。
    pub fn jra_base_url(mut self, url: impl Into<String>) -> Self {
        self.jra_base = url.into();
        self
    }

    /// 地方競馬のホスト（既定: `https://nar.netkeiba.com`）。
    pub fn nar_base_url(mut self, url: impl Into<String>) -> Self {
        self.nar_base = url.into();
        self
    }

    /// [`Client`] を作る。URL の形が正しくないとき、設定が正しくないときは `Error::Config`。
    pub fn build(self) -> Result<Client> {
        let http = reqwest::Client::builder()
            .user_agent(self.user_agent)
            .timeout(self.timeout)
            .build()
            .map_err(|e| Error::Config(format!("HTTP クライアントを作れません: {e}")))?;
        Ok(Client {
            inner: Arc::new(Inner {
                http,
                jra_base: normalize_base(&self.jra_base)?,
                nar_base: normalize_base(&self.nar_base)?,
                min_interval: self.min_interval,
                cool_down: self.cool_down,
                cache: self.cache,
                last_start: Mutex::new(None),
                blocked_until: std::sync::Mutex::new(None),
            }),
        })
    }
}

/// netkeiba の取得クライアント。`Clone` しても、リクエストの間隔は共有される。
#[derive(Debug, Clone)]
pub struct Client {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    http: reqwest::Client,
    jra_base: String,
    nar_base: String,
    min_interval: Duration,
    cool_down: Duration,
    cache: Option<PageCache>,
    /// ロックを持ったまま待つので、同時の呼び出しも間隔を守る。
    last_start: Mutex<Option<Instant>>,
    /// 断られたあと、送ってよくなる時刻。順番待ちの間にも書けるよう、上のロックとは分ける。
    blocked_until: std::sync::Mutex<Option<Instant>>,
}

impl Client {
    /// 既定の設定で作る。
    pub fn new() -> Result<Self> {
        ClientBuilder::default().build()
    }

    /// 設定を組み立てる。
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// 開催日カレンダーを取る。`date` は "20261108" 形式（空や None なら既定の日）。
    pub async fn kaisai_calendar(
        &self,
        date: Option<&str>,
        organizer: Organizer,
    ) -> Result<KaisaiCalendar> {
        let date = date
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(check_date)
            .transpose()?;
        let base = self.base(organizer);
        let url = match date {
            Some(d) => format!("{base}/top/race_list_get_date_list.html?kaisai_date={d}"),
            None => format!("{base}/top/race_list_get_date_list.html"),
        };
        let html = self.get_text(&url).await?;
        parse::calendar::parse_kaisai_calendar(&html, organizer, date)
    }

    /// 1 日のレース一覧を取る。`date` は "20261108" 形式。
    pub async fn race_list(&self, date: &str, organizer: Organizer) -> Result<Vec<VenueRaces>> {
        let date = check_date(date.trim())?;
        let url = format!(
            "{}/top/race_list_sub.html?kaisai_date={date}",
            self.base(organizer)
        );
        let html = self.get_text(&url).await?;
        parse::race_list::parse_race_list(&html, organizer)
    }

    /// 1 レース分（出馬表・オッズ・確定していれば結果と払戻）を取る。
    ///
    /// `input` はレース ID か、レースの URL。出馬表（過去走つき）が空なら、出馬表（過去走なし）を試す。
    /// どちらも空なら `Error::NotFound`。オッズが未発売のときは `Error::NotYetPublished` ではなく
    /// `odds == OddsStatus::NotOnSale` で返す。結果が未確定のときは `payouts` が空。
    pub async fn race(&self, input: &str) -> Result<RaceDetail> {
        let id = parse::parse_race_id(input)?;
        let base = self.base(id.organizer);

        let past_url = format!("{base}/race/shutuba_past.html?race_id={}", id.id);
        let past = match self.get_text(&past_url).await {
            Ok(html) => match parse::shutuba_past::parse(&html, &id.id, &past_url) {
                Ok(page) if !page.entries.is_empty() => Some(page),
                // 表が無い、または空。出馬表（過去走なし）のほうを試す
                Ok(_) | Err(Error::Parse { .. }) => None,
                Err(e) => return Err(e),
            },
            Err(e) => return Err(e),
        };
        let ShutubaPage {
            mut info,
            mut entries,
            odds_keys,
        } = match past {
            Some(page) => page,
            None => {
                let url = format!("{base}/race/shutuba.html?race_id={}", id.id);
                let html = self.get_text(&url).await?;
                parse::shutuba::parse(&html, &id.id, &url)?
            }
        };
        if entries.is_empty() {
            return Err(Error::NotFound {
                what: format!("レースID {} の出馬表", id.id),
            });
        }

        // オッズ（地方競馬は取りに行かない）と結果のページは、互いに関係しないので同時に取る
        let result_url = format!("{base}/race/result.html?race_id={}", id.id);
        let odds_fut = async {
            if id.organizer == Organizer::Jra {
                Some(tokio::join!(
                    self.win_place_odds(&id.id),
                    self.combo_odds(&id.id)
                ))
            } else {
                None
            }
        };
        let (odds, result_html) = tokio::join!(odds_fut, self.get_text(&result_url));

        let (win, combo, status) = match odds {
            None => (None, ComboOdds::default(), OddsStatus::NotApplicable),
            Some((win, combo)) => {
                let win = not_yet_to_none(win)?;
                let combo = not_yet_to_none(combo)?;
                match (win, combo) {
                    (None, None) => (None, ComboOdds::default(), OddsStatus::NotOnSale),
                    (win, combo) => (win, combo.unwrap_or_default(), OddsStatus::Available),
                }
            }
        };
        if let Some(map) = &win {
            parse::odds::apply_win_place(&mut entries, map, &odds_keys);
        }

        // 結果のページが無い（404）ときは、まだ確定していないものとして扱う。それ以外の失敗は返す
        let result_page = match result_html {
            Ok(html) => parse::result::parse_result_page(&html),
            Err(Error::NotFound { .. }) => ResultPage::default(),
            Err(e) => return Err(e),
        };
        let mut payouts = Vec::new();
        if !result_page.rows.is_empty() {
            parse::result::apply_result_rows(&mut entries, &result_page.rows, true);
            info.is_finished = true;
            payouts = result_page.payouts;
        }

        info.head_count = entries.iter().filter(|e| !e.is_scratched).count() as u32;
        Ok(RaceDetail {
            info,
            entries,
            payouts,
            combo_odds: combo,
            odds: status,
        })
    }

    /// レースの確定結果と払戻を取る（保存した予想の照合などに使う）。
    ///
    /// 結果がまだ確定していないときは `Error::NotYetPublished`。
    pub async fn race_result(&self, input: &str) -> Result<RaceResult> {
        let id = parse::parse_race_id(input)?;
        let url = format!(
            "{}/race/result.html?race_id={}",
            self.base(id.organizer),
            id.id
        );
        let html = self.get_text(&url).await?;
        let page = parse::result::parse_result_page(&html);
        if page.rows.is_empty() {
            return Err(Error::NotYetPublished {
                what: format!("レースID {} の結果", id.id),
            });
        }
        Ok(RaceResult {
            rows: page.rows,
            payouts: page.payouts,
        })
    }

    /// 中央競馬の単勝・複勝オッズを取る。キーは馬番。
    ///
    /// まだ発売されていないときは `Error::NotYetPublished`。
    /// 1 つ目の URL の応答にオッズが無ければ、`action=init` を外した URL を 1 回だけ試す。
    pub async fn win_place_odds(&self, race_id: &str) -> Result<WinPlaceOdds> {
        let id = jra_race_id(race_id)?;
        match self.fetch_win_place(&id, true).await {
            // 断られたとき（403 など）や通信の失敗では、同じ相手に送り直さない
            Err(Error::NotYetPublished { .. } | Error::Decode { .. }) => {
                self.fetch_win_place(&id, false).await
            }
            other => other,
        }
    }

    /// 中央競馬の組み合わせ馬券のオッズ（馬連・ワイド・馬単・3連複・3連単）を取る。
    ///
    /// 券種はすべて空のときだけ `Error::NotYetPublished`。一部の券種だけ空なら、その券種は空のまま返す。
    pub async fn combo_odds(&self, race_id: &str) -> Result<ComboOdds> {
        let id = jra_race_id(race_id)?;
        // 5 券種は互いに関係しないので同時に取る（間隔の制限は Client 側で守られる）
        let u_umaren = self.odds_url(&id, ComboPool::Umaren.type_id(), true);
        let u_wide = self.odds_url(&id, ComboPool::Wide.type_id(), true);
        let u_umatan = self.odds_url(&id, ComboPool::Umatan.type_id(), true);
        let u_sanrenpuku = self.odds_url(&id, ComboPool::Sanrenpuku.type_id(), true);
        let u_sanrentan = self.odds_url(&id, ComboPool::Sanrentan.type_id(), true);
        let (t4, t5, t6, t7, t8) = tokio::try_join!(
            self.get_text(&u_umaren),
            self.get_text(&u_wide),
            self.get_text(&u_umatan),
            self.get_text(&u_sanrenpuku),
            self.get_text(&u_sanrentan),
        )?;
        let combo = ComboOdds {
            umaren: or_empty(parse::odds::parse_combo_pool(&t4, ComboPool::Umaren))?,
            wide: or_empty(parse::odds::parse_combo_pool(&t5, ComboPool::Wide))?,
            wide_max: or_empty(parse::odds::parse_wide_max(&t5))?,
            umatan: or_empty(parse::odds::parse_combo_pool(&t6, ComboPool::Umatan))?,
            sanrenpuku: or_empty(parse::odds::parse_combo_pool(&t7, ComboPool::Sanrenpuku))?,
            sanrentan: or_empty(parse::odds::parse_combo_pool(&t8, ComboPool::Sanrentan))?,
        };
        if combo.umaren.is_empty()
            && combo.wide.is_empty()
            && combo.umatan.is_empty()
            && combo.sanrenpuku.is_empty()
            && combo.sanrentan.is_empty()
        {
            return Err(Error::NotYetPublished {
                what: format!("レースID {} の組み合わせオッズ", id),
            });
        }
        Ok(combo)
    }

    fn base(&self, organizer: Organizer) -> &str {
        match organizer {
            Organizer::Jra => &self.inner.jra_base,
            Organizer::Nar => &self.inner.nar_base,
        }
    }

    async fn fetch_win_place(&self, id: &str, init: bool) -> Result<WinPlaceOdds> {
        let url = self.odds_url(id, 1, init);
        let text = self.get_text(&url).await?;
        parse::odds::parse_win_place(&text)
    }

    /// オッズ API の URL。`init` が true なら action=init をつける。
    fn odds_url(&self, race_id: &str, type_id: u8, init: bool) -> String {
        let action = if init { "&action=init" } else { "" };
        format!(
            "{}/api/api_get_jra_odds.html?pid=api_get_jra_odds&input=UTF-8&output=json&race_id={race_id}&type={type_id}{action}&compress=0",
            self.inner.jra_base
        )
    }

    /// 次のリクエストを送ってよい時刻まで待つ。前回の開始時刻からの間隔を守る。
    /// 断られてから間もないときは、待たずに `CoolingDown` を返す。
    async fn wait_turn(&self) -> Result<()> {
        self.check_cool_down()?;
        let mut last = self.inner.last_start.lock().await;
        if let Some(prev) = *last {
            tokio::time::sleep_until(prev + self.inner.min_interval).await;
        }
        // 待っている間に、ほかの呼び出しが断られたかもしれない
        self.check_cool_down()?;
        *last = Some(Instant::now());
        Ok(())
    }

    fn check_cool_down(&self) -> Result<()> {
        let until = *self.blocked_until();
        let left = until.map_or(Duration::ZERO, |t| {
            t.saturating_duration_since(Instant::now())
        });
        if left.is_zero() {
            Ok(())
        } else {
            Err(Error::CoolingDown { retry_after: left })
        }
    }

    fn blocked_until(&self) -> std::sync::MutexGuard<'_, Option<Instant>> {
        self.inner
            .blocked_until
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// 本文を取る。404 は `NotFound`、それ以外の失敗ステータスは `HttpStatus`。
    /// 本文は UTF-8 として読めればそのまま、読めなければ EUC-JP として読む。
    async fn get_text(&self, url: &str) -> Result<String> {
        if let Some(cache) = &self.inner.cache {
            if let Some(text) = cache.read(url)? {
                return Ok(text);
            }
        }
        self.wait_turn().await?;
        let resp = self
            .inner
            .http
            .get(url)
            .header(ACCEPT_LANGUAGE, "ja,en-US;q=0.9,en;q=0.8")
            .send()
            .await
            .map_err(|source| Error::Network {
                url: url.to_string(),
                source,
            })?;
        let status = resp.status();
        if status == StatusCode::NOT_FOUND {
            return Err(Error::NotFound {
                what: url.to_string(),
            });
        }
        if status == StatusCode::FORBIDDEN || status == StatusCode::TOO_MANY_REQUESTS {
            *self.blocked_until() = Some(Instant::now() + self.inner.cool_down);
        }
        if !status.is_success() {
            return Err(Error::HttpStatus {
                status: status.as_u16(),
                url: url.to_string(),
            });
        }
        let bytes = resp.bytes().await.map_err(|source| Error::Network {
            url: url.to_string(),
            source,
        })?;
        let text = decode_body(&bytes);
        if let Some(cache) = &self.inner.cache {
            cache.write(url, &text)?;
        }
        Ok(text)
    }
}

/// UTF-8 として読めれば UTF-8、読めなければ EUC-JP として読む。
fn decode_body(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => EUC_JP.decode(bytes).0.into_owned(),
    }
}

/// 日付は 8 桁の数字（"20261108"）だけを受け付ける。URL に入れる前に確かめる。
fn check_date(date: &str) -> Result<&str> {
    if date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()) {
        Ok(date)
    } else {
        Err(Error::InvalidInput(format!(
            "日付は 20261108 のような 8 桁です: {date}"
        )))
    }
}

/// オッズの API の「まだ公開されていない」を、None として扱う（ほかの失敗はそのまま返す）。
fn not_yet_to_none<T>(result: Result<T>) -> Result<Option<T>> {
    match result {
        Ok(v) => Ok(Some(v)),
        Err(Error::NotYetPublished { .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

/// 券種ごとの「まだ公開されていない」は、空の表として扱う。
fn or_empty<T: Default>(result: Result<T>) -> Result<T> {
    match result {
        Err(Error::NotYetPublished { .. }) => Ok(T::default()),
        other => other,
    }
}

/// レース ID（または URL）を受けて、中央競馬の ID だけを返す。地方競馬のオッズは対象外。
fn jra_race_id(input: &str) -> Result<String> {
    let id = parse::parse_race_id(input)?;
    if id.organizer != Organizer::Jra {
        return Err(Error::InvalidInput(
            "オッズは中央競馬（JRA）のレースだけ対象です".to_string(),
        ));
    }
    Ok(id.id)
}

/// 基底の URL を確かめて、末尾の / を取る。
fn normalize_base(url: &str) -> Result<String> {
    reqwest::Url::parse(url)
        .map_err(|e| Error::Config(format!("URL が正しくありません ({url}): {e}")))?;
    Ok(url.trim_end_matches('/').to_string())
}
