//! 取得の動作を、手元のサーバー（tests/common）で確かめる。
//! 使う HTML と JSON はすべて合成したもので、実際の netkeiba のページは使っていない。

mod common;

use common::{serve, Route};
use encoding_rs::EUC_JP;
use netkeiba_client::{Client, Error, OddsStatus, Organizer};
use std::time::Duration;

const RACE_LIST: &str = r#"<dl class="RaceList_DataList"><dt><p class="RaceList_DataTitle">5回 東京 2日目</p>
    <span class="Shiba">良</span><span class="Da">稍重</span></dt>
    <dd><ul><li class="RaceList_DataItem"><a href="/race/shutuba.html?race_id=202605010101">
    <div class="Race_Num">1R</div><span class="ItemTitle">テスト特別</span>
    <span class="RaceList_Itemtime">10:05</span><span class="RaceList_ItemLong">芝1600m</span>
    <span class="RaceList_Itemnumber">16頭</span></a></li></ul></dd></dl>"#;

const CALENDAR: &str = r#"<div id="prevBtn" date="20261101"></div><div id="nextBtn" date="20261115"></div>
    <ul id="date_list_sub"><li date="20261108" class="Active"><a title="11月8日(日)">11/8</a><span class="Sun"></span></li></ul>"#;

/// 出馬表（過去走つき）。2 頭。馬番は揃っている。
const SHUTUBA_PAST: &str = r#"<html><body>
    <div class="RaceName">テスト記念</div>
    <div class="RaceData01">15:05発走 / 芝1400m 右 外 C / 良 / 直線：中追風</div>
    <div class="RaceData02"><span>5回</span><span>京都</span><span>7日目</span></div>
    <table id="sort_table">
      <tr class="HorseList"><td>1</td><td>1</td>
        <td class="Horse_Info"><div class="Horse01">テストサイアー</div>
          <div class="Horse02"><a href="https://db.netkeiba.com/horse/9000000001">テストホースA</a></div>
          <div class="Horse05"><a href="https://db.netkeiba.com/trainer/result/recent/09001">美浦・テスト</a></div>
          <div class="Horse06"><span class="kyakusitu">先</span>中2週</div></td>
        <td class="Jockey"><span class="Barei">牝3</span><a href="https://db.netkeiba.com/jockey/result/recent/09101">騎手A</a><span>55.0</span></td></tr>
      <tr class="HorseList Cancel"><td>1</td><td>2</td>
        <td class="Horse_Info"><div class="Horse01">テストサイアー</div>
          <div class="Horse02"><a href="https://db.netkeiba.com/horse/9000000002">テストホースB</a></div>
          <div class="Horse05"><a href="https://db.netkeiba.com/trainer/result/recent/09002">美浦・テスト2</a></div>
          <div class="Horse06"><span class="kyakusitu">差</span>中3週</div></td>
        <td class="Jockey"><span class="Barei">牡4</span><a href="https://db.netkeiba.com/jockey/result/recent/09102">騎手B</a><span>57.0</span></td></tr>
    </table></body></html>"#;

/// 結果がまだ無いページ（着順の行が無い）。
const RESULT_UNFINISHED: &str = "<html><body><div>未確定</div></body></html>";

const ODDS_AVAILABLE: &str = r#"{"status":"result","data":{"odds":{
    "1":{"01":["3.5","0","2"],"02":["12.0","0","5"]},
    "2":{"01":["1.5","2.0"],"02":["3.0","5.0"]}}}}"#;

const ODDS_NOT_ON_SALE: &str = r#"{"status":"NG","data":{"odds":{}}}"#;

fn client_for(server: &common::TestServer) -> Client {
    Client::builder()
        .jra_base_url(&server.base)
        .nar_base_url(&server.base)
        .min_interval(Duration::ZERO)
        .build()
        .expect("クライアント")
}

#[tokio::test]
async fn default_user_agent_names_this_crate() {
    let server = serve(vec![Route::html("/top/race_list_sub", RACE_LIST)]);
    let client = Client::builder()
        .jra_base_url(&server.base)
        .min_interval(Duration::ZERO)
        .build()
        .unwrap();
    client.race_list("20261108", Organizer::Jra).await.unwrap();
    let log = server.log.lock().unwrap();
    let head = log[0].head.to_ascii_lowercase();
    assert!(head.contains("user-agent: netkeiba-client/0.1.0"), "{head}");
}

#[tokio::test]
async fn min_interval_is_kept_across_clones_and_concurrent_calls() {
    let server = serve(vec![Route::html("/top/race_list_sub", RACE_LIST)]);
    let interval = Duration::from_millis(300);
    let client = Client::builder()
        .jra_base_url(&server.base)
        .min_interval(interval)
        .build()
        .unwrap();

    // 同じ Client のクローン 3 つから同時に呼ぶ。待ち時間は共有されるはず
    let (second, third) = (client.clone(), client.clone());
    let (a, b, c) = tokio::join!(
        client.race_list("20261108", Organizer::Jra),
        second.race_list("20261108", Organizer::Jra),
        third.race_list("20261108", Organizer::Jra),
    );
    a.unwrap();
    b.unwrap();
    c.unwrap();

    let times: Vec<_> = server.log.lock().unwrap().iter().map(|h| h.at).collect();
    assert_eq!(times.len(), 3);
    for pair in times.windows(2) {
        let gap = pair[1].duration_since(pair[0]);
        // 受け付けの時刻のずれを見込んで、8 割を下限にする
        assert!(
            gap >= interval.mul_f64(0.8),
            "リクエストの間隔が短すぎます: {gap:?}"
        );
    }
}

#[tokio::test]
async fn calendar_is_read_through_the_client() {
    let server = serve(vec![Route::html(
        "/top/race_list_get_date_list.html",
        CALENDAR,
    )]);
    let cal = client_for(&server)
        .kaisai_calendar(Some(" 20261108 "), Organizer::Jra)
        .await
        .unwrap();
    assert_eq!(cal.current_target, "20261108");
    assert_eq!(cal.dates.len(), 1);
    let log = server.log.lock().unwrap();
    assert!(
        log[0].path.ends_with("kaisai_date=20261108"),
        "{}",
        log[0].path
    );
}

#[tokio::test]
async fn date_must_be_eight_digits_before_any_request() {
    let server = serve(vec![]);
    let err = client_for(&server)
        .race_list("2026-11-08&x=1", Organizer::Jra)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::InvalidInput(_)), "got {err:?}");
    assert!(server.log.lock().unwrap().is_empty());
}

#[tokio::test]
async fn non_200_status_is_an_error_with_the_status() {
    let server = serve(vec![Route::raw(
        "/top/race_list_sub",
        500,
        "text/plain; charset=UTF-8",
        b"oops".to_vec(),
    )]);
    let err = client_for(&server)
        .race_list("20261108", Organizer::Jra)
        .await
        .unwrap_err();
    assert!(
        matches!(err, Error::HttpStatus { status: 500, .. }),
        "got {err:?}"
    );
}

#[tokio::test]
async fn not_found_is_its_own_error() {
    let server = serve(vec![]);
    let err = client_for(&server)
        .race_list("20261108", Organizer::Jra)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::NotFound { .. }), "got {err:?}");
}

#[tokio::test]
async fn unrecognised_page_is_a_parse_error_not_an_empty_list() {
    let server = serve(vec![Route::html(
        "/top/race_list_sub",
        "<html><body>メンテナンス中</body></html>",
    )]);
    let err = client_for(&server)
        .race_list("20261108", Organizer::Jra)
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Parse { .. }), "got {err:?}");
}

#[tokio::test]
async fn euc_jp_body_is_decoded() {
    // UTF-8 として読めない本文（EUC-JP）を返す。日本語が正しく読めること
    let (bytes, _, had_errors) = EUC_JP.encode(RACE_LIST);
    assert!(!had_errors);
    let server = serve(vec![Route::raw(
        "/top/race_list_sub",
        200,
        "text/html; charset=EUC-JP",
        bytes.into_owned(),
    )]);
    let venues = client_for(&server)
        .race_list("20261108", Organizer::Jra)
        .await
        .unwrap();
    assert_eq!(venues[0].venue_name, "5回 東京 2日目");
    assert_eq!(venues[0].short_venue, "東京");
    assert_eq!(venues[0].races[0].title, "テスト特別");
}

#[tokio::test]
async fn race_reports_odds_not_on_sale_as_a_status_not_a_failure() {
    let server = serve(vec![
        Route::html("/race/shutuba_past.html", SHUTUBA_PAST),
        Route::html("/api/api_get_jra_odds.html", ODDS_NOT_ON_SALE),
        Route::html("/race/result.html", RESULT_UNFINISHED),
    ]);
    let detail = client_for(&server).race("202608050710").await.unwrap();
    assert_eq!(detail.odds, OddsStatus::NotOnSale);
    assert!(!detail.info.is_finished);
    assert!(detail.payouts.is_empty());
    assert_eq!(detail.entries.len(), 2);
    assert_eq!(detail.entries[0].win_odds, None);
    // 取消の馬は残すが、頭数には数えない
    assert!(detail.entries[1].is_scratched);
    assert_eq!(detail.info.head_count, 1);
}

#[tokio::test]
async fn race_fills_odds_when_available() {
    let server = serve(vec![
        Route::html("/race/shutuba_past.html", SHUTUBA_PAST),
        Route::html("/api/api_get_jra_odds.html", ODDS_AVAILABLE),
        Route::html("/race/result.html", RESULT_UNFINISHED),
    ]);
    let detail = client_for(&server).race("202608050710").await.unwrap();
    assert_eq!(detail.odds, OddsStatus::Available);
    let first = &detail.entries[0];
    assert_eq!(first.win_odds, Some(3.5));
    assert_eq!(first.place_odds_min, Some(1.5));
    assert_eq!(first.place_odds_max, Some(2.0));
    assert_eq!(first.popularity, Some(2));
}

#[tokio::test]
async fn local_race_does_not_request_odds() {
    let server = serve(vec![
        Route::html("/race/shutuba_past.html", SHUTUBA_PAST),
        Route::html("/race/result.html", RESULT_UNFINISHED),
    ]);
    // 競馬場コード 45（川崎）は地方競馬
    let detail = client_for(&server).race("202645010101").await.unwrap();
    assert_eq!(detail.odds, OddsStatus::NotApplicable);
    assert!(server
        .log
        .lock()
        .unwrap()
        .iter()
        .all(|h| !h.path.starts_with("/api/")));
}

#[tokio::test]
async fn race_result_before_publication_is_not_yet_published() {
    let server = serve(vec![Route::html("/race/result.html", RESULT_UNFINISHED)]);
    let err = client_for(&server)
        .race_result("202608050710")
        .await
        .unwrap_err();
    assert!(matches!(err, Error::NotYetPublished { .. }), "got {err:?}");
}

#[tokio::test]
async fn bad_base_url_is_a_config_error() {
    let err = Client::builder()
        .jra_base_url("not a url")
        .build()
        .unwrap_err();
    assert!(matches!(err, Error::Config(_)), "got {err:?}");
}

fn refusing(status: u16) -> common::TestServer {
    serve(vec![Route::raw("/", status, "text/plain", Vec::new())])
}

#[tokio::test]
async fn after_a_refusal_nothing_is_sent_until_the_cool_down_ends() {
    for status in [403, 429] {
        let server = refusing(status);
        let client = Client::builder()
            .jra_base_url(&server.base)
            .min_interval(Duration::ZERO)
            .cool_down(Duration::from_millis(300))
            .build()
            .unwrap();
        let get = |c: Client| async move { c.race_list("20261108", Organizer::Jra).await };
        let first = get(client.clone()).await.unwrap_err();
        assert!(matches!(first, Error::HttpStatus { status: s, .. } if s == status));
        let second = get(client.clone()).await.unwrap_err();
        assert!(matches!(second, Error::CoolingDown { .. }), "{second:?}");
        assert_eq!(server.log.lock().unwrap().len(), 1);

        tokio::time::sleep(Duration::from_millis(350)).await;
        get(client).await.unwrap_err();
        assert_eq!(server.log.lock().unwrap().len(), 2, "時間が過ぎれば送る");
    }
}

#[tokio::test]
async fn calls_already_waiting_for_their_turn_also_stop_after_a_refusal() {
    let server = refusing(403);
    let client = Client::builder()
        .jra_base_url(&server.base)
        .min_interval(Duration::from_millis(200))
        .build()
        .unwrap();
    let get = || client.race_list("20261108", Organizer::Jra);
    let _ = tokio::join!(get(), get(), get(), get());
    assert_eq!(server.log.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_server_error_does_not_start_the_cool_down() {
    let server = refusing(500);
    let client = client_for(&server);
    for _ in 0..2 {
        let err = client
            .race_list("20261108", Organizer::Jra)
            .await
            .unwrap_err();
        assert!(matches!(err, Error::HttpStatus { status: 500, .. }));
    }
}

#[tokio::test]
async fn cached_pages_are_reused_until_they_expire_and_failures_are_not_cached() {
    let dir = std::env::temp_dir().join(format!("netkeiba-client-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let server = serve(vec![Route::html("/top/race_list_sub", RACE_LIST)]);
    let with_ttl = |ms| {
        Client::builder()
            .jra_base_url(&server.base)
            .min_interval(Duration::ZERO)
            .cache(&dir, Duration::from_millis(ms))
            .build()
            .unwrap()
    };
    let hits = || server.log.lock().unwrap().len();

    let a = with_ttl(60_000)
        .race_list("20261108", Organizer::Jra)
        .await
        .unwrap();
    let b = with_ttl(60_000)
        .race_list("20261108", Organizer::Jra)
        .await
        .unwrap();
    assert_eq!(hits(), 1, "作り直したクライアントでも使い回す");
    assert_eq!(a[0].races[0].race_id, b[0].races[0].race_id);
    with_ttl(60_000)
        .race_list("20261109", Organizer::Jra)
        .await
        .unwrap();
    assert_eq!(hits(), 2, "別の日は別のページ");
    with_ttl(0)
        .race_list("20261108", Organizer::Jra)
        .await
        .unwrap();
    assert_eq!(hits(), 3, "期限切れなら取り直す");

    for _ in 0..2 {
        with_ttl(60_000)
            .race_result("202605010101")
            .await
            .unwrap_err();
    }
    assert_eq!(hits(), 5, "404 は保存しない");
    let _ = std::fs::remove_dir_all(&dir);
}
