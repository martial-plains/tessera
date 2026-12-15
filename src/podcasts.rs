use crate::library::{self as lib, Res};
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::{io::Read, path::PathBuf, sync::{Mutex, MutexGuard}, time::Duration};

#[derive(Default, Clone)]
pub struct Status { pub running: usize, pub errors: Vec<String> }
static STATUS: Mutex<Status> = Mutex::new(Status { running: 0, errors: Vec::new() });
pub fn status() -> MutexGuard<'static, Status> { STATUS.lock().unwrap_or_else(|e| e.into_inner()) }

struct Episode {
    guid: String, title: String, date: String, url: String, video: bool, transcript: String, transcript_type: String, about: String, seconds: i64,
    season: i64, number: i64, kind: String, explicit: bool, image: String, notes: String, chapters: String, people: String, has_chapters: bool,
}
struct Show { title: String, author: String, about: String, image: String }

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(n, _)| n);
        if let Some(end) = end {
            let ent = &rest[1..end];
            let rep = match ent {
                "amp" => Some('&'), "lt" => Some('<'), "gt" => Some('>'), "quot" => Some('"'), "apos" => Some('\''), "nbsp" => Some(' '),
                "rsquo" => Some('’'), "lsquo" => Some('‘'), "ldquo" => Some('“'), "rdquo" => Some('”'), "ndash" => Some('–'),
                "mdash" => Some('—'), "hellip" => Some('…'),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
                _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(c) = rep { out.push(c); rest = &rest[end + 1..]; continue }
        }
        out.push('&');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

fn plain(text: &str, limit: usize) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in text.chars() {
        match c { '<' => { tag = true; out.push(' ') } '>' if tag => tag = false, _ if !tag => out.push(c), _ => {} }
    }
    unescape(&out).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(limit).collect()
}

fn notes_text(src: &str, limit: usize) -> String {
    let html = src.contains('<');
    let mut out = String::new();
    let mut link: Option<(String, usize)> = None;
    let mut skip = false;
    let mut rest = src;
    let text = |t: &str, out: &mut String, skip: bool| {
        if skip { return }
        let t = unescape(t);
        if html {
            let mut space = out.ends_with(|c: char| c.is_whitespace()) || out.is_empty();
            for c in t.chars() {
                if c.is_whitespace() { if !space { out.push(' '); space = true } } else { out.push(c); space = false }
            }
        } else { out.push_str(&t) }
    };
    loop {
        let Some(i) = rest.find('<') else { text(rest, &mut out, skip); break };
        text(&rest[..i], &mut out, skip);
        rest = &rest[i..];
        let Some(j) = rest.find('>') else { break };
        let tag = &rest[1..j];
        rest = &rest[j + 1..];
        let closing = tag.starts_with('/');
        let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").to_lowercase();
        match name.as_str() {
            "script" | "style" => skip = !closing,
            "br" => out.push('\n'),
            "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "blockquote" => out.push_str("\n\n"),
            "li" if !closing => out.push_str("\n• "),
            "a" if !closing => {
                let lower = tag.to_lowercase();
                let href = lower.find("href=").map(|n| {
                    let v = &tag[n + 5..];
                    let q = v.chars().next().unwrap_or(' ');
                    if q == '"' || q == '\'' { v[1..].split(q).next().unwrap_or("").to_string() } else { v.split_whitespace().next().unwrap_or("").to_string() }
                }).unwrap_or_default();
                link = Some((unescape(&href), out.len()));
            }
            "a" => if let Some((href, at)) = link.take() {
                let words = out[at..].trim().replace(']', ")").replace('[', "(");
                let ok = (href.starts_with("https://") || href.starts_with("http://")) && !href.contains(char::is_whitespace);
                if ok && !words.is_empty() { out.truncate(at); out.push_str(&format!("[{words}]({})", href.replace(')', "%29"))) }
            },
            _ => {}
        }
    }
    let lines: Vec<&str> = out.lines().map(str::trim).collect();
    let mut tidy = String::new();
    let mut blank = 0;
    for l in lines {
        if l.is_empty() { blank += 1; continue }
        if !tidy.is_empty() { tidy.push_str(if blank > 0 { "\n\n" } else { "\n" }) }
        blank = 0;
        tidy.push_str(l);
    }
    tidy.chars().take(limit).collect()
}

fn seconds(text: &str) -> i64 {
    text.split(':').try_fold(0i64, |total, part| part.trim().parse::<f64>().ok()
        .map(|n| total.saturating_mul(60).saturating_add(n as i64))).unwrap_or(0)
}

fn parse(xml: &str) -> Res<(Show, Vec<Episode>)> {
    let doc = roxmltree::Document::parse_with_options(xml,
        roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() })?;
    let child = |n: roxmltree::Node, name: &str| n.children().find(|c| c.has_tag_name(name))
        .and_then(|c| c.text()).unwrap_or("").trim().to_string();
    let named = |n: roxmltree::Node, name: &str| n.children().filter(|c| c.tag_name().name() == name)
        .filter_map(|c| c.text()).map(str::trim).find(|t| !t.is_empty()).unwrap_or("").to_string();
    let first = |n: roxmltree::Node, names: &[&str]| names.iter().map(|k| named(n, k)).find(|t| !t.is_empty()).unwrap_or_default();
    let channel = doc.descendants().find(|n| n.has_tag_name("channel")).ok_or("That link is not a podcast RSS feed")?;
    let channel_people: Vec<Value> = channel.children().filter(|c| c.tag_name().name() == "person")
        .filter_map(|c| { let n = plain(c.text().unwrap_or(""), 80); if n.is_empty() { None } else { Some(json!({ "name": n, "role": plain(c.attribute("role").unwrap_or("host"), 30).to_lowercase() })) } })
        .take(12).collect();
    let episodes: Vec<Episode> = channel.children().filter(|n| n.has_tag_name("item")).filter_map(|item| {
        let media = item.children().find(|c| c.has_tag_name("enclosure"))?;
        let url = media.attribute("url")?.trim().to_string();
        if !url.starts_with("https://") && !url.starts_with("http://") { return None }
        let guid = child(item, "guid");
        let number = |names: &[&str]| first(item, names).trim().parse::<i64>().unwrap_or(0).max(0);
        let attr = |name: &str, key: &str| item.children().filter(|c| c.tag_name().name() == name)
            .filter_map(|c| c.attribute(key)).map(str::trim).find(|v| !v.is_empty()).unwrap_or("").to_string();
        let rank = |t: &str| -> Option<u8> {
            let t = t.to_lowercase();
            if t.contains("vtt") { Some(0) } else if t.contains("srt") || t.contains("subrip") { Some(1) } else if t.contains("json") { Some(2) }
            else if t.contains("html") { Some(3) } else if t == "text/plain" { Some(4) } else { None }
        };
        let best = item.children().filter(|c| c.tag_name().name() == "transcript")
            .filter_map(|c| Some((rank(c.attribute("type")?)?, c.attribute("type")?, c.attribute("url")?)))
            .filter(|(_, _, u)| u.starts_with("http")).min_by_key(|(r, _, _)| *r);
        let raw_notes = first(item, &["encoded", "description", "summary", "subtitle"]);
        let mut people: Vec<Value> = item.children().filter(|c| c.tag_name().name() == "person")
            .filter_map(|c| { let n = plain(c.text().unwrap_or(""), 80); if n.is_empty() { None } else { Some(json!({ "name": n, "role": plain(c.attribute("role").unwrap_or("host"), 30).to_lowercase() })) } })
            .take(12).collect();
        if people.is_empty() { people = channel_people.clone() }
        let notes = notes_text(&raw_notes, 20_000);
        let chapters_url = Some(attr("chapters", "url")).filter(|u| u.starts_with("http")).unwrap_or_default();
        let explicit = matches!(first(item, &["explicit"]).to_lowercase().as_str(), "yes" | "true" | "explicit");
        let kind = first(item, &["episodeType"]).to_lowercase();
        Some(Episode {
            guid: if guid.is_empty() { url.clone() } else { guid },
            title: child(item, "title"),
            date: child(item, "pubDate"),
            video: media.attribute("type").is_some_and(|t| t.starts_with("video")),
            transcript: best.map(|b| b.2.to_string()).unwrap_or_default(),
            transcript_type: best.map(|b| b.1.to_lowercase()).unwrap_or_default(),
            about: plain(&first(item, &["summary", "description", "subtitle"]), 400),
            notes: notes.clone(),
            seconds: seconds(&named(item, "duration")),
            season: number(&["season"]), number: number(&["episode"]),
            kind: if kind == "trailer" || kind == "bonus" { kind } else { String::new() },
            explicit,
            image: Some(attr("image", "href")).filter(|u| u.starts_with("https://")).unwrap_or_default(),
            chapters: chapters_url.clone(),
            people: serde_json::to_string(&people).unwrap_or_else(|_| "[]".into()),
            has_chapters: !chapters_url.is_empty() || !chapters_from_notes(&notes).is_empty(),
            url,
        })
    }).take(300).collect(); // feeds list the newest first
    if episodes.is_empty() { return Err("No playable episodes in that feed".into()) }
    let image = channel.children().filter(|c| c.tag_name().name() == "image")
        .filter_map(|c| c.attribute("href").map(String::from).or_else(|| Some(named(c, "url"))))
        .find(|u| u.starts_with("https://")).unwrap_or_default();
    Ok((Show { title: child(channel, "title"), author: plain(&named(channel, "author"), 100),
        about: plain(&first(channel, &["description", "summary"]), 800), image }, episodes))
}

fn update(db_path: &PathBuf, feed: &str) -> Res<()> {
    let response = ureq::AgentBuilder::new().timeout(Duration::from_secs(60)).build().get(feed).call()?;
    let mut xml = String::new();
    response.into_reader().take(50_000_000).read_to_string(&mut xml)?;
    let (show, episodes) = parse(&xml)?;
    let db = lib::open(db_path)?;
    let tx = db.unchecked_transaction()?;
    db.execute("INSERT INTO feeds(url,title,author,about,image) VALUES(?1,?2,?3,?4,?5) ON CONFLICT(url) DO UPDATE SET title=?2, author=?3, about=?4, image=?5",
        [feed, &show.title, &show.author, &show.about, &show.image])?;
    for e in episodes.iter().rev() {
        db.execute("INSERT INTO episodes(feed,guid,title,date,url,video,transcript,about,seconds,transcript_type,season,number,kind,explicit,image,notes,chapters,people,has_chapters) \
                    VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) \
                    ON CONFLICT(feed,guid) DO UPDATE SET title=excluded.title, url=excluded.url, video=excluded.video, transcript=excluded.transcript, about=excluded.about, seconds=excluded.seconds, \
                    transcript_type=excluded.transcript_type, season=excluded.season, number=excluded.number, kind=excluded.kind, explicit=excluded.explicit, image=excluded.image, \
                    notes=excluded.notes, chapters=excluded.chapters, people=excluded.people, has_chapters=excluded.has_chapters",
                   params![feed, e.guid, e.title, e.date, e.url, e.video, e.transcript, e.about, e.seconds, e.transcript_type, e.season, e.number, e.kind, e.explicit, e.image, e.notes, e.chapters, e.people, e.has_chapters])?;
    }
    tx.commit()?;
    Ok(())
}

pub fn preview(feed: &str) -> Res<Value> {
    let response = ureq::AgentBuilder::new().timeout(Duration::from_secs(60)).build().get(feed).call()?;
    let mut xml = String::new();
    response.into_reader().take(50_000_000).read_to_string(&mut xml)?;
    let (show, episodes) = parse(&xml)?;
    let image = show.image.clone();
    Ok(json!({
        "show": { "title": show.title, "author": show.author, "about": show.about, "image": image.clone() },
        "episodes": episodes.into_iter().take(100).map(|e| json!({
            "id": null, "feed": feed, "title": e.title, "date": e.date, "url": e.url,
            "video": e.video, "transcript": !e.transcript.is_empty(), "about": e.about,
            "seconds": e.seconds, "position": 0, "played": false, "image": if e.image.is_empty() { image.clone() } else { e.image.clone() },
            "season": e.season, "number": e.number, "kind": e.kind, "explicit": e.explicit, "has_chapters": e.has_chapters,
            "notes": e.notes.chars().take(3000).collect::<String>(),
            "people": serde_json::from_str::<Value>(&e.people).unwrap_or(json!([]))
        })).collect::<Vec<_>>()
    }))
}

pub fn start(db_path: PathBuf, feeds: Vec<String>) {
    let task_id = match crate::tasks::start(&db_path, "podcast_refresh", "Refresh podcasts", format!("Refreshing {} podcast feeds", feeds.len()).as_str()) {
        Ok(id) => Some(id),
        Err(e) => { eprintln!("Could not record podcast refresh task: {e}"); None }
    };
    {
        let mut s = status();
        if s.running == 0 { s.errors.clear() }
        s.running += 1;
    }
    std::thread::spawn(move || {
        let mut errors = Vec::new();
        for feed in feeds {
            if task_id.is_some_and(|id| crate::tasks::cancelled(&db_path, id)) { break }
            let result = std::panic::catch_unwind(|| update(&db_path, &feed).map_err(|e| e.to_string()));
            if let Err(e) = result.unwrap_or_else(|_| Err("could not read the feed".into())) {
                let error = format!("{feed}: {e}");
                status().errors.push(error.clone());
                errors.push(error);
            }
        }
        status().running -= 1;
        if let Some(id) = task_id {
            let cancelled = crate::tasks::cancelled(&db_path, id);
            let message = if cancelled { "Cancelled by administrator".to_string() } else if errors.is_empty() { "Podcast refresh completed".to_string() } else { errors.join("\n") };
            let task_status = if cancelled { "cancelled" } else if errors.is_empty() { "completed" } else { "failed" };
            crate::tasks::finish(&db_path, id, task_status, &message);
        }
    });
}

pub fn feeds(db: &Connection) -> Res<Vec<String>> {
    let list = db.prepare("SELECT url FROM feeds")?.query_map([], |r| r.get(0))?.collect::<Result<_, _>>()?;
    Ok(list)
}

pub fn list(db: &Connection, user: i64) -> Res<Value> {
    Ok(json!({
        "feeds": lib::rows(db, &format!("SELECT f.url,f.title,f.author,f.about,f.image FROM feeds f JOIN subs s ON s.url=f.url WHERE s.user_id={user} ORDER BY f.title COLLATE NOCASE"))?,
        "episodes": lib::rows(db, &format!("SELECT e.id,e.feed,e.title,e.date,e.url,e.video,e.about,e.seconds,IFNULL(e.transcript,'')!='' AS transcript, \
            IFNULL(e.season,0) AS season, IFNULL(e.number,0) AS number, IFNULL(e.kind,'') AS kind, IFNULL(e.explicit,0) AS explicit, IFNULL(e.image,'') AS image, \
            IFNULL(e.has_chapters,0) AS has_chapters, \
            IFNULL(p.position,0) AS position, IFNULL(p.played,0) AS played, IFNULL(p.at,0) AS at FROM episodes e JOIN subs s ON s.url=e.feed AND s.user_id={user} \
            LEFT JOIN progress p ON p.episode_id=e.id AND p.user_id={user} ORDER BY e.id DESC"))?
    }))
}

pub struct Cue { pub t: f64, pub who: String, pub text: String }

fn clock(text: &str) -> Option<f64> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    if parts.is_empty() || parts.len() > 3 { return None }
    parts.iter().try_fold(0f64, |t, p| p.trim().replace(',', ".").parse::<f64>().ok().map(|n| t * 60.0 + n))
}

pub fn transcript_cues(body: &str, kind: &str) -> (Vec<Cue>, String) {
    let body = body.trim_start_matches('\u{feff}').trim();
    let mut cues = Vec::new();
    if body.starts_with('{') || body.starts_with('[') {
        if let Ok(v) = serde_json::from_str::<Value>(body) {
            let list = v["segments"].as_array().or(v["cues"].as_array()).or(v.as_array()).cloned().unwrap_or_default();
            for c in list {
                let t = ["startTime", "start", "startsAt", "begin"].iter().find_map(|k| c[*k].as_f64().or_else(|| c[*k].as_str().and_then(clock)));
                let text = ["body", "text", "content"].iter().find_map(|k| c[*k].as_str()).unwrap_or("").trim().to_string();
                let who = ["speaker", "who"].iter().find_map(|k| c[*k].as_str()).unwrap_or("").trim().to_string();
                if let (Some(t), false) = (t, text.is_empty()) { cues.push(Cue { t, who, text }) }
            }
        }
    } else if body.contains("-->") {
        for block in body.replace('\r', "").split("\n\n") {
            let rows: Vec<&str> = block.split('\n').collect();
            let Some(i) = rows.iter().position(|r| r.contains("-->")) else { continue };
            let Some(t) = clock(rows[i].split("-->").next().unwrap_or("")) else { continue };
            let words = rows[i + 1..].join(" ");
            let who = words.find("<v").and_then(|n| { let r = &words[n + 2..]; let r = r.trim_start_matches(|c: char| c == '.' || c.is_alphanumeric()); r.split('>').next().map(|x| x.trim().to_string()) }).unwrap_or_default();
            let text = plain(&words, 2000);
            if !text.is_empty() { cues.push(Cue { t, who, text }) }
        }
    }
    let words = if !cues.is_empty() { cues.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join("\n") }
        else if kind.contains("html") || body.starts_with('<') { notes_text(body, 400_000).replace("[", "").replace("](", " (") }
        else { body.chars().take(400_000).collect() };
    (cues, words)
}

pub fn chapters_from_notes(notes: &str) -> Vec<(f64, String)> {
    let mut out: Vec<(f64, String)> = Vec::new();
    for line in notes.lines() {
        let l = line.trim().trim_start_matches('•').trim().trim_start_matches(['(', '[']);
        let end = l.find(|c: char| !(c.is_ascii_digit() || c == ':')).unwrap_or(l.len());
        let stamp = &l[..end];
        if !stamp.contains(':') || stamp.starts_with(':') || stamp.ends_with(':') { continue }
        let Some(t) = clock(stamp) else { continue };
        let title = l[end..].trim_start_matches(|c: char| c == ')' || c == ']' || c == '-' || c == '–' || c == '—' || c == ':' || c.is_whitespace());
        let title = if let (Some(a), Some(b)) = (title.find('['), title.find("](")) { if a == 0 && b > a { title[1..b].to_string() } else { title.to_string() } } else { title.to_string() };
        let title: String = title.chars().take(120).collect();
        if title.is_empty() { continue }
        if out.last().is_some_and(|(p, _)| t <= *p) { return Vec::new() }
        out.push((t, title));
    }
    if out.len() >= 3 && out[0].0 <= 180.0 { out } else { Vec::new() }
}

fn chapter_list(text: &str) -> Vec<Value> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or(Value::Null);
    let mut list: Vec<Value> = v["chapters"].as_array().into_iter().flatten().filter(|c| c["toc"].as_bool() != Some(false)).filter_map(|c| {
        let t = c["startTime"].as_f64()?;
        let title = plain(c["title"].as_str().unwrap_or(""), 120);
        let pic = |k: &str| c[k].as_str().filter(|u| u.starts_with("http")).unwrap_or("").to_string();
        if title.is_empty() { None } else { Some(json!({ "t": t, "title": title, "img": pic("img"), "url": pic("url") })) }
    }).collect();
    list.sort_by(|a, b| a["t"].as_f64().partial_cmp(&b["t"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
    list.truncate(300);
    list
}

pub fn info(db_path: &std::path::Path, episode: i64) -> Res<Value> {
    let db = lib::open(db_path)?;
    let (notes, chapters, people, season, number, kind, explicit, image, title, date): (String, String, String, i64, i64, String, i64, String, String, String) =
        db.query_row("SELECT IFNULL(notes,''),IFNULL(chapters,''),IFNULL(people,'[]'),IFNULL(season,0),IFNULL(number,0),IFNULL(kind,''),IFNULL(explicit,0),IFNULL(image,''),IFNULL(title,''),IFNULL(date,'') FROM episodes WHERE id=?",
            [episode], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)))?;
    drop(db);
    let mut list = Vec::new();
    let mut from = "";
    if !chapters.is_empty() {
        if let Some(text) = crate::remote_text(&chapters, 1_000_000) { list = chapter_list(&text) }
        if !list.is_empty() { from = "file" }
    }
    if list.is_empty() {
        list = chapters_from_notes(&notes).into_iter().map(|(t, title)| json!({ "t": t, "title": title, "img": "", "url": "" })).collect();
        if !list.is_empty() { from = "notes" }
    }
    Ok(json!({ "title": title, "date": date, "notes": notes, "chapters": list, "chapters_from": from,
        "people": serde_json::from_str::<Value>(&people).unwrap_or(json!([])), "season": season, "number": number,
        "kind": kind, "explicit": explicit != 0, "image": image }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_audio_and_video() {
        let (show, e) = super::parse("<rss><channel><title>Show</title>\
            <item><title>A</title><enclosure url='https://x/a.mp4' type='video/mp4'/></item>\
            <item><title>Bad</title><enclosure url='javascript:1' type='audio/mpeg'/></item></channel></rss>").unwrap();
        assert_eq!((show.title.as_str(), e.len(), e[0].video), ("Show", 1, true));
        assert_eq!((super::seconds("1:02:03"), super::seconds("90"), super::seconds("x")), (3723, 90, 0));
        assert_eq!(super::plain("<p>Hi &amp; <b>bye</b></p>", 50), "Hi & bye");
    }

    #[test]
    fn reads_extra_feed_details() {
        let (_, e) = super::parse("<rss xmlns:itunes='i' xmlns:podcast='p' xmlns:content='c'><channel><title>S</title>\
            <podcast:person role='host'>Ana Ruiz</podcast:person>\
            <item><title>A</title><enclosure url='https://x/a.mp3' type='audio/mpeg'/><itunes:season>3</itunes:season><itunes:episode>12</itunes:episode>\
            <itunes:episodeType>bonus</itunes:episodeType><itunes:explicit>yes</itunes:explicit><itunes:image href='https://x/i.jpg'/>\
            <podcast:chapters url='https://x/c.json' type='application/json+chapters'/>\
            <podcast:transcript url='https://x/t.txt' type='text/plain'/><podcast:transcript url='https://x/t.json' type='application/json'/>\
            <podcast:person role='guest'>Tom Beck</podcast:person>\
            <content:encoded><![CDATA[<p>Hello <a href=\"https://x.test/a?b=1&amp;c=2\">the report</a>.</p><ul><li>One</li><li>Two</li></ul>]]></content:encoded></item></channel></rss>").unwrap();
        let e = &e[0];
        assert_eq!((e.season, e.number, e.kind.as_str(), e.explicit), (3, 12, "bonus", true));
        assert_eq!((e.image.as_str(), e.chapters.as_str(), e.transcript.as_str()), ("https://x/i.jpg", "https://x/c.json", "https://x/t.json"));
        assert!(e.people.contains("Tom Beck") && !e.people.contains("Ana"));
        assert_eq!(e.notes, "Hello [the report](https://x.test/a?b=1&c=2).\n\n• One\n• Two");
        assert_eq!(super::unescape("a &#8217; b &#x2019; &amp; &bogus; &"), "a ’ b ’ & &bogus; &");
    }

    #[test]
    fn reads_transcripts_of_every_kind() {
        let vtt = "WEBVTT\n\n00:00:01.000 --> 00:00:03.000\n<v Ana>Hello there</v>\n\n1:05.500 --> 1:08.000\nSecond line";
        let (cues, _) = super::transcript_cues(vtt, "text/vtt");
        assert_eq!((cues.len(), cues[0].who.as_str(), cues[0].text.as_str(), cues[1].t), (2, "Ana", "Hello there", 65.5));
        let srt = "1\n00:00:02,500 --> 00:00:04,000\nHi\n";
        assert_eq!(super::transcript_cues(srt, "application/x-subrip").0[0].t, 2.5);
        let json = r#"{"version":"1.0.0","segments":[{"speaker":"Tom","startTime":4.5,"endTime":6,"body":"Well"},{"startTime":7,"body":" "}]}"#;
        let (cues, words) = super::transcript_cues(json, "application/json");
        assert_eq!((cues.len(), cues[0].who.as_str(), words.as_str()), (1, "Tom", "Well"));
        let (cues, words) = super::transcript_cues("<p>One &amp; two</p><p>Three</p>", "text/html");
        assert!(cues.is_empty() && words.contains("One & two") && words.contains("Three"));
        assert_eq!(super::transcript_cues("just words", "text/plain").1, "just words");
    }

    #[test]
    fn finds_chapters_in_show_notes() {
        let notes = "Intro text\n\n0:00 Cold open\n• 6:40 – The last crossing\n(23:15) What the council said\n1:02:03 [Listener mail](https://x.test)";
        let c = super::chapters_from_notes(notes);
        assert_eq!((c.len(), c[1].0, c[3].0, c[3].1.as_str()), (4, 400.0, 3723.0, "Listener mail"));
        assert!(super::chapters_from_notes("Call us at 5:30 on Sunday\n6:00 Another").is_empty());
        let list = super::chapter_list(r#"{"chapters":[{"startTime":30,"title":"B"},{"startTime":0,"title":"A","img":"https://x/i.png"},{"startTime":5,"title":"Hidden","toc":false}]}"#);
        assert_eq!((list.len(), list[0]["title"].as_str(), list[1]["t"].as_f64()), (2, Some("A"), Some(30.0)));
    }
}
