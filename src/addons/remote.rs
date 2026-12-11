//! HTTP music addons. A manifest describes a catalog; requests and responses are data.

use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use futures_util::StreamExt as _;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use url::Url;

use crate::model::{Link, Thumb, Track};
use crate::stream::Shared;

const PREFIX: &str = "local:addon-";
const JSON_LIMIT: usize = 2 << 20;
const AUDIO_LIMIT: usize = 600 << 20;
const SEARCH_TIMEOUT: Duration = Duration::from_secs(7);
const STREAM_TIMEOUT: Duration = Duration::from_secs(45);

#[derive(Clone, Serialize, Deserialize)]
pub struct Addon {
    pub id: String,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    #[serde(with = "url_string")]
    base: Url,
    defaults: Vec<(String, String)>,
    stream_endpoint: bool,
}

mod url_string {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};
    use url::Url;

    pub fn serialize<S: Serializer>(value: &Url, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(value.as_str())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Url, D::Error> {
        let value = String::deserialize(deserializer)?;
        let url = Url::parse(&value).map_err(D::Error::custom)?;
        super::validate_url(&url).map_err(D::Error::custom)?;
        Ok(url)
    }
}

impl Addon {
    pub fn host(&self) -> &str {
        self.base.host_str().unwrap_or_default()
    }

    fn endpoint(&self, path: &[&str], quality: Option<&str>) -> Result<Url> {
        let mut url = endpoint(&self.base, path)?;
        if !self.defaults.is_empty() {
            url.query_pairs_mut().extend_pairs(&self.defaults);
        }
        if let Some(quality) = quality {
            let parameters: Vec<_> = url
                .query_pairs()
                .into_owned()
                .filter(|(key, _)| key != "quality")
                .collect();
            url.query_pairs_mut()
                .clear()
                .extend_pairs(parameters)
                .append_pair("quality", quality);
        }
        Ok(url)
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Manifest {
    id: String,
    name: String,
    version: String,
    resources: Vec<String>,
    settings: Vec<Setting>,
    bitchord_auth: Value,
    check_valid_lossless: Value,
}

#[derive(Deserialize)]
struct Setting {
    key: String,
    #[serde(default)]
    default: Value,
    #[serde(default)]
    options: Value,
}

fn setting_text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Bool(_) | Value::Number(_) => Some(value.to_string()),
        _ => None,
    }
}

#[derive(Deserialize)]
struct SearchReply {
    #[serde(default)]
    tracks: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    id: Option<String>,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    duration: Option<f64>,
    #[serde(rename = "artworkURL")]
    artwork: Option<String>,
    #[serde(rename = "albumArtworkURL")]
    album_artwork: Option<String>,
    #[serde(rename = "streamURL")]
    stream: Option<String>,
}

#[derive(Clone)]
struct Playback {
    direct: Option<Url>,
    duration_ms: u64,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StreamReply {
    url: Option<String>,
    manifest: Option<String>,
    media_type: Option<String>,
    encrypted: Value,
    codec: Option<String>,
    format: Option<String>,
    bitrate: Option<f64>,
}

impl StreamReply {
    fn audio_label(&self) -> Option<String> {
        let codec = self.codec.as_deref().or(self.format.as_deref())?.trim();
        let mut label = match codec.to_ascii_lowercase().as_str() {
            "flac" => "FLAC",
            "alac" => "ALAC",
            "wav" | "pcm" => "WAV",
            "aac" => "AAC",
            "mp3" => "MP3",
            "vorbis" => "Ogg Vorbis",
            "m4a" => "M4A",
            _ => return None,
        }
        .to_owned();
        if let Some(bitrate) = self.bitrate.filter(|b| *b > 0.0 && *b <= 50_000_000.0) {
            let kbps = if bitrate >= 8_000.0 {
                bitrate / 1000.0
            } else {
                bitrate
            };
            label.push_str(&format!(" {kbps:.0} kbps"));
        }
        Some(label)
    }
}

static ROWS: LazyLock<Mutex<VecDeque<(String, Playback)>>> = LazyLock::new(Default::default);

fn base(raw: &str) -> Result<Url> {
    let mut url = Url::parse(raw.trim()).context("Enter a complete addon URL")?;
    validate_url(&url)?;
    url.set_fragment(None);
    let path = url.path().trim_end_matches('/');
    let last = path.rsplit('/').next().unwrap_or_default();
    let root = if last.eq_ignore_ascii_case("manifest.json") {
        &path[..path.len() - last.len()]
    } else {
        path
    };
    let root = format!("{}/", root.trim_end_matches('/'));
    url.set_path(&root);
    Ok(url)
}

fn validate_url(url: &Url) -> Result<()> {
    ensure!(
        matches!(url.scheme(), "http" | "https") && url.host_str().is_some(),
        "Use an HTTP or HTTPS URL"
    );
    ensure!(
        url.username().is_empty() && url.password().is_none(),
        "The URL must not contain a username or password"
    );
    Ok(())
}

fn endpoint(base: &Url, path: &[&str]) -> Result<Url> {
    let mut url = base.clone();
    url.path_segments_mut()
        .map_err(|()| anyhow::anyhow!("Invalid addon URL"))?
        .pop_if_empty()
        .extend(path);
    Ok(url)
}

fn link(base: &Url, raw: &str) -> Option<Url> {
    if raw.trim().is_empty() {
        return None;
    }
    let url = base.join(raw).ok()?;
    validate_url(&url).ok()?;
    Some(url)
}

fn flag(value: &Value) -> bool {
    match value {
        Value::Null | Value::Bool(false) => false,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !matches!(s.trim().to_ascii_lowercase().as_str(), "" | "false" | "0"),
        _ => true,
    }
}

async fn body(url: Url, limit: usize, timeout: Duration) -> Result<Vec<u8>> {
    let mut response = crate::proxy::http()
        .get(url)
        .timeout(timeout)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(reqwest::Error::without_url)?;
    ensure!(
        response.content_length().is_none_or(|n| n <= limit as u64),
        "Addon response is too large"
    );
    let mut data = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(reqwest::Error::without_url)?
    {
        ensure!(
            data.len() + chunk.len() <= limit,
            "Addon response is too large"
        );
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

async fn json<T: DeserializeOwned>(url: Url, timeout: Duration) -> Result<T> {
    let data = body(url, JSON_LIMIT, timeout).await?;
    serde_json::from_slice(&data).context("The addon sent an invalid JSON response")
}

pub async fn inspect(raw: &str) -> Result<Addon> {
    let base = base(raw)?;
    let (addon, _) = read_manifest(base).await?;
    Ok(addon)
}

async fn read_manifest(base: Url) -> Result<(Addon, Vec<(String, String)>)> {
    let manifest: Manifest = json(endpoint(&base, &["manifest.json"])?, SEARCH_TIMEOUT)
        .await
        .context("Couldn't read manifest.json")?;
    ensure!(
        !manifest.name.trim().is_empty() || !manifest.id.trim().is_empty(),
        "The manifest must name the addon"
    );
    ensure!(
        !flag(&manifest.bitchord_auth),
        "This addon requires BitChord authentication"
    );
    ensure!(
        !flag(&manifest.check_valid_lossless),
        "This addon requires lossless output verification"
    );
    let declares = |resource: &str| {
        manifest
            .resources
            .iter()
            .any(|r| r.eq_ignore_ascii_case(resource))
    };
    ensure!(
        manifest.resources.is_empty() || declares("search"),
        "This addon does not offer track search"
    );
    let stream_endpoint = manifest.resources.is_empty() || declares("stream");
    let configured: HashSet<_> = base
        .query_pairs()
        .map(|(key, _)| key.into_owned())
        .collect();
    let mut defaults = Vec::new();
    let mut qualities = Vec::new();
    for setting in manifest.settings {
        if setting.key == "quality" {
            let mut seen = HashSet::new();
            qualities.extend(setting.options.as_array().into_iter().flatten().filter_map(
                |option| {
                    let value = setting_text(option.get("value")?)?;
                    seen.insert(value.clone()).then(|| {
                        let label = option
                            .get("label")
                            .and_then(setting_text)
                            .unwrap_or_else(|| value.clone());
                        (value, label)
                    })
                },
            ));
        }
        if matches!(setting.key.as_str(), "" | "q") || configured.contains(&setting.key) {
            continue;
        }
        if let Some(value) = setting_text(&setting.default) {
            defaults.push((setting.key, value));
        }
    }
    if !configured.contains("quality") && !defaults.iter().any(|(key, _)| key == "quality") {
        let default = qualities.first().map_or("LOSSLESS", |(value, _)| value);
        defaults.push(("quality".to_owned(), default.to_owned()));
    }
    Ok((
        Addon {
            id: uuid::Uuid::new_v4().simple().to_string(),
            name: if manifest.name.trim().is_empty() {
                manifest.id
            } else {
                manifest.name
            },
            version: manifest.version,
            enabled: true,
            base,
            defaults,
            stream_endpoint,
        },
        qualities,
    ))
}

pub fn list() -> Vec<Addon> {
    super::lock().config.remote.clone()
}

fn edit(change: impl FnOnce(&mut Vec<Addon>) -> Result<()>) -> Result<()> {
    let mut state = super::lock();
    let mut config = state.config.clone();
    change(&mut config.remote)?;
    super::write_config(&state.file, &config).context("Couldn't save addon settings")?;
    state.config.remote = config.remote;
    Ok(())
}

pub fn install(addon: Addon) -> Result<()> {
    edit(|list| {
        ensure!(
            !list.iter().any(|existing| existing.base == addon.base),
            "This addon is already installed"
        );
        list.push(addon);
        Ok(())
    })
}

pub fn set_enabled(id: &str, enabled: bool) -> Result<()> {
    edit(|list| {
        if let Some(addon) = list.iter_mut().find(|addon| addon.id == id) {
            addon.enabled = enabled;
        }
        Ok(())
    })
}

pub fn remove(id: &str) -> Result<()> {
    edit(|list| {
        list.retain(|addon| addon.id != id);
        Ok(())
    })
}

pub fn is_remote(id: &str) -> bool {
    id.starts_with(PREFIX)
}

pub fn is_enabled(id: &str) -> bool {
    split_id(id).is_some_and(|(source, _)| {
        let source = source_parts(source).0;
        super::lock()
            .config
            .remote
            .iter()
            .any(|addon| addon.id == source && addon.enabled)
    })
}

fn split_id(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix(PREFIX)?.split_once('.')
}

fn source_parts(source: &str) -> (&str, Option<&str>) {
    source
        .split_once('~')
        .map_or((source, None), |(source, quality)| (source, Some(quality)))
}

#[derive(Clone)]
pub struct Quality {
    pub addon: String,
    pub label: String,
    pub track: Track,
}

/// Ask each catalog for the recording, then resolve its declared qualities without
/// downloading audio. The menu uses the selected quality again when playback starts.
pub async fn qualities(track: &Track, sources: Vec<Addon>) -> Vec<Quality> {
    let native = split_id(&track.id).map(|(source, key)| (source_parts(source).0, key));
    futures_util::future::join_all(sources.into_iter().map(|source| async move {
        let Ok((mut addon, mut options)) = read_manifest(source.base).await else {
            return Vec::new();
        };
        addon.id = source.id;
        if !addon.stream_endpoint {
            return Vec::new();
        }
        let key = if let Some((_, key)) = native.filter(|(id, _)| *id == addon.id) {
            key.to_owned()
        } else {
            let query = format!(
                "{} {}",
                track.title,
                track.artists.first().map_or("", |a| a.name.as_str())
            );
            let Ok(matches) = search_one(&addon, query.trim()).await else {
                return Vec::new();
            };
            let Some(candidate) = matches
                .iter()
                .find(|candidate| same_recording(track, candidate))
            else {
                return Vec::new();
            };
            let Some((_, key)) = split_id(&candidate.id) else {
                return Vec::new();
            };
            key.to_owned()
        };
        if options.is_empty() {
            let value = addon
                .base
                .query_pairs()
                .find(|(key, _)| key == "quality")
                .map(|(_, value)| value.into_owned())
                .or_else(|| {
                    addon
                        .defaults
                        .iter()
                        .find(|(key, _)| key == "quality")
                        .map(|(_, value)| value.clone())
                })
                .unwrap_or_else(|| "LOSSLESS".to_owned());
            options.push((value, String::new()));
        }
        futures_util::stream::iter(options.into_iter().take(12).map(|(value, label)| {
            let (addon, key) = (&addon, &key);
            async move {
                let request = addon.endpoint(&["stream", key], Some(&value)).ok()?;
                let reply: StreamReply = json(request, SEARCH_TIMEOUT).await.ok()?;
                stream_link(addon, &reply)?;
                let label = if label.is_empty() {
                    reply.audio_label().unwrap_or_default()
                } else {
                    label
                };
                let encoded = URL_SAFE_NO_PAD.encode(value.as_bytes());
                let id = format!("{PREFIX}{}~{encoded}.{key}", addon.id);
                Some(Quality {
                    addon: addon.name.clone(),
                    label,
                    track: Track {
                        id,
                        video: false,
                        music_video: false,
                        stands_for: None,
                        ..track.clone()
                    },
                })
            }
        }))
        .buffered(4)
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .flatten()
        .collect()
    }))
    .await
    .into_iter()
    .flatten()
    .collect()
}

fn same_recording(track: &Track, candidate: &Track) -> bool {
    use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

    fn fold(text: &str) -> String {
        text.nfkc()
            .flat_map(char::to_lowercase)
            .map(|c| {
                if c.is_alphanumeric() || is_combining_mark(c) {
                    c
                } else {
                    ' '
                }
            })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
    let title = fold(&track.title);
    if title.is_empty()
        || title != fold(&candidate.title)
        || track
            .duration
            .zip(candidate.duration)
            .is_some_and(|(a, b)| a.abs_diff(b) > 5)
    {
        return false;
    }
    track.artists.iter().any(|artist| {
        let name = fold(&artist.name);
        !name.is_empty()
            && candidate.artists.iter().any(|credit| {
                credit
                    .name
                    .split([',', '&', ';'])
                    .any(|credit| fold(credit) == name)
                    || fold(&credit.name) == name
            })
    })
}

pub struct Results {
    pub source: String,
    pub name: String,
    pub tracks: Vec<Track>,
}

pub async fn search(query: &str) -> Vec<Results> {
    let sources = list().into_iter().filter(|addon| addon.enabled);
    futures_util::future::join_all(sources.map(|addon| async move {
        match search_one(&addon, query).await {
            Ok(tracks) if !tracks.is_empty() => Some(Results {
                source: addon.id,
                name: addon.name,
                tracks,
            }),
            Ok(_) => None,
            Err(error) => {
                log::warn!("addon search failed: {error:#}");
                None
            }
        }
    }))
    .await
    .into_iter()
    .flatten()
    .collect()
}

async fn search_one(addon: &Addon, query: &str) -> Result<Vec<Track>> {
    let mut url = addon.endpoint(&["search"], None)?;
    url.query_pairs_mut().append_pair("q", query);
    let reply: SearchReply = json(url, SEARCH_TIMEOUT).await?;
    let mut rows = ROWS.lock().unwrap_or_else(|e| e.into_inner());
    let mut seen = HashSet::new();
    Ok(reply
        .tracks
        .into_iter()
        .filter_map(|row| {
            let id = row
                .id
                .filter(|id| !id.trim().is_empty() && !matches!(id.as_str(), "." | ".."))?;
            let title = row.title.filter(|title| !title.trim().is_empty())?;
            let id = format!("{PREFIX}{}.{id}", addon.id);
            let direct = row.stream.as_deref().and_then(|url| link(&addon.base, url));
            if !seen.insert(id.clone()) || (!addon.stream_endpoint && direct.is_none()) {
                return None;
            }
            let duration = row
                .duration
                .filter(|d| *d >= 1.0 && *d <= f64::from(u32::MAX))
                .map(|d| d as u32);
            let artwork = [row.artwork, row.album_artwork]
                .into_iter()
                .flatten()
                .find_map(|url| link(&addon.base, &url));
            let track = Track {
                id: id.clone(),
                title,
                artists: row.artist.and_then(named).into_iter().collect(),
                album: row.album.and_then(named),
                duration,
                thumbs: artwork
                    .into_iter()
                    .map(|url| Thumb {
                        url: url.into(),
                        width: 512,
                        height: 512,
                    })
                    .collect(),
                ..Track::default()
            };
            rows.retain(|(key, _)| *key != id);
            rows.push_back((
                id,
                Playback {
                    direct,
                    duration_ms: u64::from(duration.unwrap_or(0)) * 1000,
                },
            ));
            if rows.len() > 2048 {
                rows.pop_front();
            }
            Some(track)
        })
        .take(40)
        .collect())
}

fn named(name: String) -> Option<Link> {
    (!name.trim().is_empty()).then_some(Link { name, id: None })
}

pub async fn open(id: &str) -> Result<Arc<Shared>> {
    let (source, track) = split_id(id).context("Invalid addon track")?;
    let (source, quality) = source_parts(source);
    let addon = list()
        .into_iter()
        .find(|addon| addon.id == source && addon.enabled)
        .context("This addon is disabled or was removed")?;
    if let Some(quality) = quality {
        let quality =
            String::from_utf8(URL_SAFE_NO_PAD.decode(quality)?).context("Invalid addon quality")?;
        return open_quality(addon, track, id, &quality).await;
    }
    open_track(&addon, track, id).await
}

async fn open_quality(addon: Addon, track: &str, id: &str, quality: &str) -> Result<Arc<Shared>> {
    let (fresh, _) = read_manifest(addon.base).await?;
    ensure!(
        fresh.stream_endpoint,
        "The addon no longer offers a stream endpoint"
    );
    let reply: StreamReply = json(
        fresh.endpoint(&["stream", track], Some(quality))?,
        STREAM_TIMEOUT,
    )
    .await?;
    let url = stream_link(&fresh, &reply).context("The selected addon quality is unavailable")?;
    load_audio(id, url, 0, reply.audio_label()).await
}

fn stream_link(addon: &Addon, answer: &StreamReply) -> Option<Url> {
    if flag(&answer.encrypted)
        || !answer
            .manifest
            .as_deref()
            .is_none_or(|s| s.is_empty() || s.eq_ignore_ascii_case("none"))
    {
        return None;
    }
    if answer
        .media_type
        .as_deref()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("hls") || kind.eq_ignore_ascii_case("dash"))
    {
        return None;
    }
    let url = link(&addon.base, answer.url.as_deref()?)?;
    direct_audio(&url).then_some(url)
}

fn direct_audio(url: &Url) -> bool {
    let extension = url.path().rsplit('.').next().unwrap_or_default();
    !(extension.eq_ignore_ascii_case("m3u8") || extension.eq_ignore_ascii_case("mpd"))
}

async fn open_track(addon: &Addon, track: &str, id: &str) -> Result<Arc<Shared>> {
    let row = ROWS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(key, _)| key == id)
        .map(|(_, row)| row.clone());
    let direct = row.as_ref().and_then(|row| row.direct.clone());
    let url = if addon.stream_endpoint {
        match json::<StreamReply>(addon.endpoint(&["stream", track], None)?, STREAM_TIMEOUT).await {
            Ok(answer) => {
                ensure!(
                    !flag(&answer.encrypted),
                    "The addon requires an encrypted stream"
                );
                stream_link(addon, &answer).or(direct)
            }
            Err(_) if direct.is_some() => direct,
            Err(error) => return Err(error).context("Couldn't resolve the addon stream"),
        }
    } else {
        direct
    }
    .context(
        "The addon did not provide a direct audio stream. Search again if this is a saved result",
    )?;
    load_audio(id, url, row.map_or(0, |row| row.duration_ms), None).await
}

async fn load_audio(
    id: &str,
    url: Url,
    duration_ms: u64,
    descriptor: Option<String>,
) -> Result<Arc<Shared>> {
    ensure!(
        direct_audio(&url),
        "The addon must provide a direct audio file"
    );
    let data = body(url, AUDIO_LIMIT, STREAM_TIMEOUT)
        .await
        .context("Couldn't load the addon audio")?;
    ensure!(!data.is_empty(), "The addon sent an empty audio file");
    let label = if data.starts_with(b"fLaC") {
        data.get(18..26)
            .and_then(|bytes| bytes.try_into().ok())
            .map(u64::from_be_bytes)
            .map(|packed| {
                (
                    ((packed >> 44) & 0xF_FFFF) as u32,
                    ((packed >> 36) & 31) as u32 + 1,
                )
            })
            .filter(|(rate, _)| *rate > 0)
            .map_or_else(
                || "Lossless · FLAC".to_owned(),
                |(rate, bits)| super::label_of("flac", rate, Some(bits)),
            )
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WAVE") {
        "WAV".to_owned()
    } else {
        descriptor.unwrap_or_else(|| "Addon audio".to_owned())
    };
    crate::quality::note(id, label);
    Ok(Shared::from_bytes_with(data, duration_ms, None, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn root_and_manifest_urls_resolve_to_the_same_endpoints() {
        let root = base("https://example.test/catalog%20one/?key=a%2Bb").unwrap();
        let manifest =
            base(" https://example.test/catalog%20one/manifest.json?key=a%2Bb ").unwrap();
        assert_eq!(root, manifest);
        assert_eq!(
            endpoint(&root, &["stream", "catalog:one/two?"])
                .unwrap()
                .as_str(),
            "https://example.test/catalog%20one/stream/catalog:one%2Ftwo%3F?key=a%2Bb",
        );
        assert!(base("file:///music/manifest.json").is_err());
        assert!(base("https://user:pw@example.test").is_err());
    }

    #[tokio::test]
    async fn an_http_addon_manifest_search_and_stream_decode_through_the_player() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/catalog", listener.local_addr().unwrap());
        let wav = {
            let mut data = Vec::new();
            data.extend_from_slice(b"RIFF");
            data.extend_from_slice(&1636u32.to_le_bytes());
            data.extend_from_slice(b"WAVEfmt ");
            data.extend_from_slice(&[
                16, 0, 0, 0, 1, 0, 1, 0, 64, 31, 0, 0, 128, 62, 0, 0, 2, 0, 16, 0,
            ]);
            data.extend_from_slice(b"data");
            data.extend_from_slice(&1600u32.to_le_bytes());
            data.resize(1644, 0);
            data
        };
        let server = tokio::spawn(async move {
            let manifest: &[u8] = br#"{"name":"Test Music","version":"1","resources":["search","stream"],"settings":[{"key":"quality","default":"FLAC","options":[{"value":"FLAC","label":"Lossless"},{"value":"24/96","label":"Hi-res"},{"value":"DRM","label":"Protected"}]}]}"#;
            let audio: &[u8] = br#"{"url":"audio.wav","manifest":"none","encrypted":false}"#;
            let mut routes: Vec<(&str, &[u8])> = vec![
                ("/catalog/manifest.json", manifest),
                ("/catalog/search?quality=FLAC&q=A+%26+B", br#"{"tracks":[{"id":"song/1","title":"A & B","artist":"Artist","duration":3.5}]}"#),
                ("/catalog/stream/song%2F1?quality=FLAC", audio),
                ("/catalog/audio.wav", &wav),
                ("/catalog/manifest.json", manifest),
                ("/catalog/search?quality=FLAC&q=A+%26+B+Artist", br#"{"tracks":[{"id":"other","title":"A & B","artist":"Different Artist","duration":3},{"id":"long","title":"A & B","artist":"Artist","duration":180},{"id":"song/1","title":"A & B","artist":"Artist","duration":3.5}]}"#),
                ("/catalog/stream/song%2F1?quality=FLAC", audio),
                ("/catalog/stream/song%2F1?quality=24%2F96", audio),
                ("/catalog/stream/song%2F1?quality=DRM", br#"{"url":"audio.wav","encrypted":true}"#),
                ("/catalog/manifest.json", manifest),
                ("/catalog/stream/song%2F1?quality=24%2F96", audio),
                ("/catalog/audio.wav", &wav),
            ];
            while !routes.is_empty() {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    request.push(socket.read_u8().await.unwrap());
                }
                let request = String::from_utf8_lossy(&request);
                let path = request.split_whitespace().nth(1).unwrap();
                let index = routes
                    .iter()
                    .position(|(expected, _)| *expected == path)
                    .unwrap_or_else(|| panic!("Unexpected request {path}"));
                let (_, body) = routes.remove(index);
                socket
                    .write_all(
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        )
                        .as_bytes(),
                    )
                    .await
                    .unwrap();
                socket.write_all(body).await.unwrap();
            }
        });
        let addon = inspect(&format!("{url}/manifest.json")).await.unwrap();
        assert_eq!(addon.name, "Test Music");
        let tracks = search_one(&addon, "A & B").await.unwrap();
        assert_eq!(tracks.len(), 1);
        let track = &tracks[0];
        assert_eq!(
            (track.title.as_str(), track.artist_line(), track.duration),
            ("A & B", "Artist".to_owned(), Some(3))
        );
        let (_, key) = split_id(&track.id).unwrap();
        let audio = open_track(&addon, key, &track.id).await.unwrap();
        assert_eq!(crate::stream::decoder(audio, true).unwrap().count(), 800);

        let listed = Track {
            id: "videoID1234".to_owned(),
            ..track.clone()
        };
        let choices = qualities(&listed, vec![addon.clone()]).await;
        assert_eq!(
            choices
                .iter()
                .map(|choice| choice.label.as_str())
                .collect::<Vec<_>>(),
            ["Lossless", "Hi-res"]
        );
        let selected = &choices[1].track.id;
        let (source, key) = split_id(selected).unwrap();
        let (source, quality) = source_parts(source);
        assert_eq!(source, addon.id);
        assert_eq!(key, "song/1");
        let quality = String::from_utf8(URL_SAFE_NO_PAD.decode(quality.unwrap()).unwrap()).unwrap();
        let audio = open_quality(addon, key, selected, &quality).await.unwrap();
        assert_eq!(crate::stream::decoder(audio, true).unwrap().count(), 800);
        server.await.unwrap();
    }
}
