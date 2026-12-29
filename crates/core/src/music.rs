//! Whether what's playing is music, as only music spins the cover unless the settings say otherwise.

/// Music players by a part of their app id, lowercase and without punctuation. Players for video as well aren't here.
const APPS: [&str; 22] = [
    "aimp",
    "amazonmusic",
    "applemusic",
    "cider",
    "clementine",
    "deezer",
    "dopamine",
    "feishin",
    "foobar2000",
    "itunes",
    "mediamonkey",
    "musicbee",
    "pandora",
    "plexamp",
    "qobuz",
    "soundcloud",
    "spotify",
    "strawberry",
    "tidal",
    "winamp",
    "youtubemusic",
    "ytmdesktop",
];
/// The smallest cover that counts, which leaves out a site's icon.
const MIN_COVER: u32 = 100;

pub fn is_music_app(app_id: &str) -> bool {
    let id: String = app_id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_lowercase();
    APPS.iter().any(|name| id.contains(name))
}

/// An album's cover is square, where a video's picture is wide.
pub fn is_album_shaped(width: u32, height: u32) -> bool {
    let longer = width.max(height);
    width.min(height) >= MIN_COVER && width.abs_diff(height) * 20 <= longer
}

pub fn is_music(app_id: &str, artist: &str, album: &str, cover: Option<(u32, u32)>) -> bool {
    is_music_app(app_id)
        || !album.is_empty()
        || (!artist.is_empty() && cover.is_some_and(|(w, h)| is_album_shaped(w, h)))
}

/// The names an app's processes could have, lowercase and without `.exe`, from the id it gives Windows for its media.
/// `Spotify.exe`, `SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify`, `Chrome` and `MSEdge` are all in use.
pub fn process_names(app_id: &str) -> Vec<String> {
    let id = app_id.to_lowercase();
    let last = id.rsplit(['!', '\\', '/']).next().unwrap_or(&id);
    let mut names = vec![last.strip_suffix(".exe").unwrap_or(last).to_owned()];
    // Firefox gives a hash of where it's installed.
    if last.len() == 16 && last.chars().all(|c| c.is_ascii_hexdigit()) {
        names.push("firefox".into());
    }
    if let Some((package, _)) = id.split_once('_') {
        names.extend(package.rsplit('.').next().map(str::to_owned));
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_music_apps_by_any_of_their_ids() {
        for id in [
            "Spotify.exe",
            "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
            "com.squirrel.TIDAL.TIDAL",
            "foobar2000.exe",
        ] {
            assert!(is_music_app(id), "{id}");
        }
        for id in ["Chrome", "MSEdge", "vlc.exe", "308046B0AF4A39CB"] {
            assert!(!is_music_app(id), "{id}");
        }
    }

    #[test]
    fn tells_an_album_from_a_video_in_a_browser() {
        assert!(is_music("Chrome", "Artist", "Album", None));
        assert!(is_music("Chrome", "Artist", "", Some((544, 544))));
        assert!(!is_music("Chrome", "Channel", "", Some((1280, 720))));
        assert!(!is_music("Chrome", "Channel", "", Some((48, 48))));
        assert!(!is_music("Chrome", "", "", Some((544, 544))));
    }

    #[test]
    fn finds_the_process_behind_a_player() {
        assert_eq!(process_names("Spotify.exe"), ["spotify"]);
        assert!(
            process_names("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify")
                .contains(&"spotify".into())
        );
        assert!(process_names("308046B0AF4A39CB").contains(&"firefox".into()));
        assert_eq!(process_names("MSEdge"), ["msedge"]);
        assert_eq!(process_names(""), [""]);
    }
}
