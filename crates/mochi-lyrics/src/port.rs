//! Pure LRC lyrics parser, binary search, and LRCLIB query normalization.

#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;

const TICKS_PER_SECOND: f64 = 10_000_000.0;

static TIMESTAMP_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"\[([0-9]+):([0-9]+(?:\.[0-9]+)?)\]").ok());

static NOISE_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\s*[\(\[][^\)\]]*\b(official|video|lyrics?|lirik|audio|visuali[sz]er|klip|clip|remaster(ed)?|hd|4k|mv)\b[^\)\]]*[\)\]]",
    )
    .ok()
});

static FEATURING_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)\s+[\(\[]?(ft\.?|feat\.?|featuring)\s.*$").ok());

static VERSION_SUFFIX_RE: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)\s+-\s+.*\b(remaster(ed)?|live|version|versi|edit|mix|mono|stereo)\b.*$").ok()
});

static CHANNEL_NOISE_RE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"(?i)(\s*-\s*Topic|VEVO|\s+Official)$").ok());

#[derive(Debug, Clone, PartialEq)]
pub struct LyricLine {
    pub time_seconds: f64,
    pub text: String,
    ticks: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackQuery {
    pub artist: String,
    pub title: String,
    pub from_browser: bool,
}

fn seconds_to_ticks(seconds: f64) -> Result<i64, &'static str> {
    if seconds.is_nan() {
        return Err("TimeSpan does not accept floating point Not-a-Number values.");
    }
    if seconds.is_infinite() {
        return Err("TimeSpan overflowed because the duration is too long.");
    }
    let ticks = (seconds * TICKS_PER_SECOND).round();
    if ticks < (i64::MIN as f64) || ticks >= (i64::MAX as f64) {
        return Err("TimeSpan overflowed because the duration is too long.");
    }
    Ok(ticks as i64)
}

fn ticks_to_seconds(ticks: i64) -> f64 {
    (ticks as f64) / TICKS_PER_SECOND
}

fn contains_ascii_ci(haystack: &str, needle_lower: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle_lower.as_bytes();
    if n.is_empty() || h.len() < n.len() {
        return false;
    }
    h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

fn is_browser_app(source_app: &str) -> bool {
    const BROWSERS: &[&str] = &["chrome", "msedge", "firefox", "brave", "opera", "vivaldi"];
    BROWSERS.iter().any(|b| contains_ascii_ci(source_app, b))
}

/// Parses LRC timestamped lyrics into sorted [`LyricLine`] entries.
///
/// # Examples
///
/// ```
/// use mochi_lyrics::port::{lyrics_index_at, parse_lyrics};
///
/// let lines = parse_lyrics("[00:10.00]First\n[00:20.00]Second\n").unwrap();
/// assert_eq!(lyrics_index_at(&lines, 15.0), 0);
/// assert_eq!(lyrics_index_at(&lines, 25.0), 1);
/// ```
pub fn parse_lyrics(lrc: &str) -> Option<Vec<LyricLine>> {
    let ts_re = TIMESTAMP_RE.as_ref()?;
    let mut lines = Vec::new();
    let mut stamps: Vec<i64> = Vec::with_capacity(4);
    for raw in lrc.split('\n') {
        stamps.clear();
        let mut last_end = 0usize;
        for cap in ts_re.captures_iter(raw) {
            let full = cap.get(0)?;
            last_end = full.end();
            let mins: i64 = cap.get(1)?.as_str().parse().ok()?;
            let secs: f64 = cap.get(2)?.as_str().parse().ok()?;
            let total_secs = (mins as f64) * 60.0 + secs;
            let ticks = seconds_to_ticks(total_secs).ok()?;
            stamps.push(ticks);
        }
        if stamps.is_empty() {
            continue;
        }
        let mut text = Some(raw[last_end..].trim().to_string());
        let last_idx = stamps.len() - 1;
        for (i, &ticks) in stamps.iter().enumerate() {
            let line_text = if i == last_idx {
                text.take().unwrap_or_default()
            } else {
                text.as_deref().unwrap_or_default().to_string()
            };
            lines.push(LyricLine {
                time_seconds: ticks_to_seconds(ticks),
                text: line_text,
                ticks,
            });
        }
    }
    if lines.is_empty() {
        None
    } else {
        lines.sort_by_key(|l| l.ticks);
        Some(lines)
    }
}

fn index_at_ticks(lines: &[LyricLine], pos_ticks: i64) -> isize {
    let mut lo: isize = 0;
    let mut hi: isize = lines.len() as isize - 1;
    let mut found: isize = -1;
    while lo <= hi {
        let mid = (lo + hi) / 2;
        if lines[mid as usize].ticks <= pos_ticks {
            found = mid;
            lo = mid + 1;
        } else {
            hi = mid - 1;
        }
    }
    found
}

pub fn lyrics_index_at(lines: &[LyricLine], position_seconds: f64) -> isize {
    let Ok(pos_ticks) = seconds_to_ticks(position_seconds) else {
        return -1;
    };
    index_at_ticks(lines, pos_ticks)
}

pub fn lyrics_until_next_line(lines: &[LyricLine], position_seconds: f64) -> Option<f64> {
    let pos_ticks = seconds_to_ticks(position_seconds).ok()?;
    let next = index_at_ticks(lines, pos_ticks) + 1;
    if (next as usize) < lines.len() {
        let diff = lines[next as usize].ticks.checked_sub(pos_ticks)?;
        Some(ticks_to_seconds(diff))
    } else {
        None
    }
}

pub fn track_query_from(title: &str, artist: &str, source_app: &str) -> TrackQuery {
    let mut artist = artist.trim();
    let mut title = title.trim();

    let is_browser = is_browser_app(source_app);
    if let Some(dash) = title.find(" - ")
        && dash > 0
        && (is_browser || artist.is_empty())
    {
        artist = &title[..dash];
        title = &title[dash + 3..];
    }

    let step1: Cow<'_, str> = match VERSION_SUFFIX_RE.as_ref() {
        Some(re) => re.replace_all(title, ""),
        None => Cow::Borrowed(title),
    };
    let step2: Cow<'_, str> = match NOISE_RE.as_ref() {
        Some(re) => re.replace_all(&step1, ""),
        None => Cow::Borrowed(step1.as_ref()),
    };
    let step3: Cow<'_, str> = match FEATURING_RE.as_ref() {
        Some(re) => re.replace_all(&step2, ""),
        None => Cow::Borrowed(step2.as_ref()),
    };
    let cleaned_title = step3.trim().to_string();
    let cleaned_artist = match CHANNEL_NOISE_RE.as_ref() {
        Some(re) => re.replace_all(artist, "").trim().to_string(),
        None => artist.trim().to_string(),
    };

    TrackQuery {
        artist: cleaned_artist,
        title: cleaned_title,
        from_browser: is_browser,
    }
}

fn dotnet_to_lower_invariant(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let mut iter = c.to_lowercase();
        let first = iter.next();
        if iter.next().is_none()
            && let Some(lc) = first
        {
            out.push(lc);
        } else {
            out.push(c);
        }
    }
    out
}

fn sha1_hex_upper(data: &[u8]) -> String {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, word) in w[..16].iter_mut().enumerate() {
            let j = i * 4;
            *word = u32::from_be_bytes([chunk[j], chunk[j + 1], chunk[j + 2], chunk[j + 3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    format!("{h0:08X}{h1:08X}{h2:08X}{h3:08X}{h4:08X}")
}

pub fn lyrics_cache_key(artist: &str, title: &str) -> String {
    let key = dotnet_to_lower_invariant(&format!("{artist}\n{title}"));
    sha1_hex_upper(key.as_bytes())
}

#[derive(Deserialize)]
struct LrcLibItem<'a> {
    #[serde(rename = "syncedLyrics", default, borrow)]
    synced_lyrics: Option<Cow<'a, str>>,
    #[serde(default)]
    duration: Option<f64>,
}

pub fn pick_best_lyrics(
    json_str: &str,
    duration_seconds: f64,
    max_duration_diff: f64,
) -> Option<String> {
    let items: Vec<LrcLibItem<'_>> = serde_json::from_str(json_str).ok()?;
    let dur_ticks = seconds_to_ticks(duration_seconds).ok()?;
    let dur_secs = ticks_to_seconds(dur_ticks);

    let mut best: Option<Cow<'_, str>> = None;
    let mut best_diff = f64::MAX;
    for item in items {
        let Some(synced) = item.synced_lyrics else {
            continue;
        };
        let mut diff = 0.0;
        if dur_ticks > 0
            && let Some(d) = item.duration
        {
            diff = (d - dur_secs).abs();
        }
        if diff > max_duration_diff {
            continue;
        }
        if diff < best_diff {
            best_diff = diff;
            best = Some(synced);
        }
    }
    best.map(Cow::into_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_sorts_multi_stamps() {
        let lines = parse_lyrics("[00:30.00]Chorus\n[00:10.00][00:50.00]Hook\n").unwrap();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].text, "Hook");
        assert_eq!(lines[1].text, "Chorus");
        assert_eq!(lines[2].text, "Hook");
        assert!(parse_lyrics("plain text without timestamps").is_none());
    }

    #[test]
    fn binary_search_and_next_line_delta_handle_boundaries() {
        let lines = parse_lyrics("[00:10.00]A\n[00:25.00]B\n").unwrap();
        assert_eq!(lyrics_index_at(&lines, 5.0), -1);
        assert_eq!(lyrics_index_at(&lines, 10.0), 0);
        assert_eq!(lyrics_index_at(&lines, 30.0), 1);
        assert_eq!(lyrics_index_at(&lines, f64::NAN), -1);

        let until = lyrics_until_next_line(&lines, 10.0).unwrap();
        assert!((until - 15.0).abs() < 1e-6);
        assert!(lyrics_until_next_line(&lines, 25.0).is_none());
        assert!(lyrics_until_next_line(&lines, f64::INFINITY).is_none());
    }

    #[test]
    fn normalizes_track_queries_cache_keys_and_best_match() {
        let q = track_query_from(
            "Artist - Song Title (Official Video) feat. Guest - Remastered 2024",
            "",
            "msedge.exe",
        );
        assert!(q.from_browser);
        assert_eq!(q.artist, "Artist");
        assert_eq!(q.title, "Song Title");

        let q_channel = track_query_from("Track", "Artist - Topic", "Spotify.exe");
        assert!(!q_channel.from_browser);
        assert_eq!(q_channel.artist, "Artist");

        assert_eq!(
            lyrics_cache_key("Artist", "Song"),
            lyrics_cache_key("artist", "song")
        );

        let candidates = r#"[
            {"duration": 210.0, "syncedLyrics": "[00:01.00]Far"},
            {"duration": 181.0, "syncedLyrics": "[00:01.00]Close"},
            {"duration": 180.0}
        ]"#;
        assert_eq!(
            pick_best_lyrics(candidates, 180.0, 5.0).as_deref(),
            Some("[00:01.00]Close")
        );
        assert!(pick_best_lyrics(candidates, 100.0, 5.0).is_none());
        assert!(pick_best_lyrics("not-json", 180.0, 5.0).is_none());
    }
}
