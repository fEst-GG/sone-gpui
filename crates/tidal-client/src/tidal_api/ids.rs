use sone_core::SoneError;

pub(crate) fn check_id(id: &str) -> Result<&str, SoneError> {
    let is_plain = !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
    match is_plain {
        true => Ok(id),
        false => Err(SoneError::InvalidId),
    }
}

#[cfg(test)]
mod tests {
    use fake_tidal::FakeTidal;
    use sone_core::SoneError;

    use super::super::test_support::{connect, USER_ID};
    use super::super::FavoriteKind;
    use super::check_id;

    const UUID: &str = "3f6c2c94-4a5e-4b1e-9d0a-7f2b1c8e6d42";

    #[test]
    fn plain_ids_pass_and_anything_that_could_leave_the_segment_is_refused() {
        for id in [UUID, "0011e4b5e5b8a0b8", "123", "for_you", "static"] {
            assert_eq!(check_id(id).ok(), Some(id));
        }
        for id in [
            "",
            ".",
            "..",
            "../sessions?x=",
            "a/b",
            "a%2Fb",
            "a?b",
            "a#b",
            "a b",
            "é",
        ] {
            assert!(matches!(check_id(id), Err(SoneError::InvalidId)), "{id:?}");
        }
    }

    #[tokio::test]
    async fn a_traversing_playlist_id_never_reaches_the_server() {
        let server = FakeTidal::start().await;
        let client = connect(&server, "token-0");

        let result = client.get_playlist_tracks("../sessions?x=").await;
        let favorite = client
            .set_favorite(USER_ID, FavoriteKind::Playlist, "../../sessions", true)
            .await;

        assert!(matches!(result, Err(SoneError::InvalidId)));
        assert!(matches!(favorite, Err(SoneError::InvalidId)));
        assert!(server.requests_to("GET", "sessions").is_empty());
        assert!(server.requests().is_empty());
    }

    #[tokio::test]
    async fn a_valid_playlist_id_reaches_the_server_unchanged() {
        let server = FakeTidal::start().await;
        server.state().add_playlist(UUID, "Road", &[1, 2]);
        let client = connect(&server, "token-0");

        let tracks = client.get_playlist_tracks(UUID).await.unwrap();

        assert_eq!(tracks.len(), 2);
        let path = format!("/v1/playlists/{UUID}/items");
        assert!(server.requests().iter().any(|request| request.path == path));
    }
}
