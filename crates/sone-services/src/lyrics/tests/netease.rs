use std::time::Duration;

use super::super::{LyricsProvider, NeteaseProvider};
use super::{make_http, make_query, FakeServer, Reply};

const SEARCH: &str = r#"{"code":200,"result":{"songs":[
    {"id":11,"name":"Other","artists":[{"name":"Artist"}],"duration":200000},
    {"id":12,"name":"Song","artists":[{"name":"Somebody"}],"duration":200000},
    {"id":13,"name":"Song","artists":[{"name":"Artist"},{"name":"Guest"}],"duration":300000},
    {"id":14,"name":"Song (Remastered)","artists":[{"name":"Artist"}],"duration":201500}
]}}"#;
const WORDS: &str = "[1000,2000](1000,500,0)one (1500,500,0)two";
const LINES: &str = "[00:01.00]one two\n[00:03.00]three";

fn make_provider(server: &FakeServer) -> NeteaseProvider {
    NeteaseProvider::new(make_http()).with_base_url(server.url.clone())
}

fn make_route(lyric_body: String) -> impl Fn(&str) -> Reply + Send + Sync + 'static {
    move |path| match path.starts_with("/api/search/get") {
        true => Reply::json(200, SEARCH),
        false => Reply::json(200, &lyric_body),
    }
}

#[tokio::test]
async fn the_match_by_title_artist_and_duration_is_asked_for_word_timed_lyrics() {
    let body = serde_json::json!({"code":200,"lrc":{"lyric":LINES},"yrc":{"lyric":WORDS}});
    let server = FakeServer::start(make_route(body.to_string())).await;

    let lyrics = make_provider(&server)
        .fetch(&make_query("Song (feat. X)", "Artist", 200))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(lyrics.provider.as_deref(), Some("NetEase"));
    assert_eq!(lyrics.lines.len(), 1);
    assert_eq!(lyrics.lines[0].words.len(), 2);
    let paths = server.paths();
    assert!(paths[0].starts_with("/api/search/get?s=Artist+Song&type=1&limit=5"));
    assert!(paths[1].starts_with("/api/song/lyric?id=14&"));
}

#[tokio::test]
async fn without_word_timing_the_line_timed_lyrics_are_used() {
    let body = serde_json::json!({"code":200,"lrc":{"lyric":LINES},"yrc":{"lyric":""}});
    let server = FakeServer::start(make_route(body.to_string())).await;

    let lyrics = make_provider(&server)
        .fetch(&make_query("Song", "Artist", 200))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(lyrics.lines.len(), 2);
    assert!(lyrics.lines[0].words.is_empty());
}

#[tokio::test]
async fn no_match_and_no_lyrics_are_misses() {
    let server = FakeServer::start(make_route("{\"code\":200,\"nolyric\":true}".into())).await;
    let query = make_query("Song", "Artist", 200);
    assert_eq!(make_provider(&server).fetch(&query).await, Ok(None));
    let far = make_query("Song", "Artist", 120);
    assert_eq!(make_provider(&server).fetch(&far).await, Ok(None));
    let empty = FakeServer::start(|_| Reply::json(200, r#"{"code":200,"result":{}}"#)).await;
    assert_eq!(make_provider(&empty).fetch(&query).await, Ok(None));
}

#[tokio::test]
async fn errors_codes_garbage_and_timeouts_are_errors() {
    let query = make_query("Song", "Artist", 200);
    for reply in [
        || Reply::json(500, "{}"),
        || Reply::json(200, "<html>blocked</html>"),
        || Reply::json(200, r#"{"code":-460,"msg":"cheating"}"#),
    ] {
        let server = FakeServer::start(move |_| reply()).await;
        assert!(make_provider(&server).fetch(&query).await.is_err());
    }
    let slow = FakeServer::start(|_| Reply::delayed(Duration::from_millis(500))).await;
    let provider = make_provider(&slow).with_timeout(Duration::from_millis(50));
    assert!(provider.fetch(&query).await.is_err());
}

#[tokio::test]
async fn credit_lines_are_dropped_from_both_formats_and_lyric_lines_with_colons_stay() {
    let yrc = concat!(
        "{\"t\":0,\"c\":[{\"tx\":\"作词: \"}]}\n",
        "[0,1000](0,1000,0)作词 : Bellamy, Matthew James\n",
        "[1000,1000](1000,1000,0)作曲 : Bellamy, Matthew James\n",
        "[5000,2000](5000,1000,0)Hey: (6000,1000,0)look\n",
    );
    let lrc =
        "[00:00.00]作词 : Bellamy, Matthew James\n[00:01.00]作曲：Bellamy\n[00:05.00]Hey: look";
    let with_words = serde_json::json!({"code":200,"lrc":{"lyric":lrc},"yrc":{"lyric":yrc}});
    let server = FakeServer::start(make_route(with_words.to_string())).await;
    let query = make_query("Song", "Artist", 200);

    let lyrics = make_provider(&server).fetch(&query).await.unwrap().unwrap();

    assert_eq!(lyrics.lines.len(), 1);
    assert_eq!(lyrics.lines[0].text, "Hey: look");
    assert_eq!(lyrics.lines[0].time_secs, 5.);

    let lines_only = serde_json::json!({"code":200,"lrc":{"lyric":lrc}});
    let server = FakeServer::start(make_route(lines_only.to_string())).await;
    let lyrics = make_provider(&server).fetch(&query).await.unwrap().unwrap();
    assert_eq!(lyrics.lines.len(), 1);
    assert_eq!(lyrics.lines[0].text, "Hey: look");
}
