use crate::library::Res;
use serde_json::{json, Value};
use std::{env, io::Read, time::Duration};

const MIRRORS: [&str; 3] = ["https://de1.api.radio-browser.info", "https://nl1.api.radio-browser.info",
                            "https://at1.api.radio-browser.info"];

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(12)).user_agent("Tessera/0.3").build()
}

pub fn web_link(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

pub fn search(query: &Value) -> Res<Value> {
    let field = |k: &str| query[k].as_str().unwrap_or("").trim().to_string();
    let mirrors: Vec<String> = match env::var("CRATE_RADIO_URL") {
        Ok(one) => vec![one],
        Err(_) => MIRRORS.iter().map(|s| s.to_string()).collect(),
    };
    let mut last = String::from("The station directory is not reachable");
    for root in mirrors {
        let mut request = agent().get(&format!("{root}/json/stations/search"))
            .query("limit", "60").query("hidebroken", "true").query("order", "clickcount").query("reverse", "true");
        for (key, param) in [("name", "name"), ("country", "countrycode"), ("tag", "tag")] {
            let value = field(key);
            if !value.is_empty() {
                let value = if key == "country" { value.to_uppercase() } else { value };
                request = request.query(param, &value);
            }
        }
        match request.call().map_err(|e| e.to_string()).and_then(|r| r.into_json::<Vec<Value>>().map_err(|e| e.to_string())) {
            Ok(list) => {
                let stations: Vec<Value> = list.iter().filter_map(|s| {
                    let url = [s["url_resolved"].as_str(), s["url"].as_str()].into_iter().flatten().find(|u| web_link(u))?;
                    let detail = [s["countrycode"].as_str(), s["codec"].as_str(), s["tags"].as_str()]
                        .into_iter().flatten().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
                    let logo = s["favicon"].as_str().filter(|l| l.starts_with("https://")).unwrap_or("");
                    Some(json!({ "name": s["name"].as_str().unwrap_or("").trim(), "url": url, "logo": logo,
                                 "detail": detail.chars().take(100).collect::<String>() }))
                }).collect();
                return Ok(json!({ "stations": stations }));
            }
            Err(e) => last = e,
        }
    }
    Err(last.into())
}

pub fn resolve(url: &str) -> Res<String> {
    let path = url.split(['?', '#']).next().unwrap_or("").to_lowercase();
    if !path.ends_with(".pls") && !path.ends_with(".m3u") {
        return Ok(url.to_string()); // direct streams and .m3u8 play as they are
    }
    let mut text = String::new();
    agent().get(url).call()?.into_reader().take(100_000).read_to_string(&mut text)?;
    text.lines().map(str::trim)
        .filter_map(|l| if l.starts_with("File") { l.split_once('=').map(|x| x.1) } else { Some(l) })
        .find(|l| web_link(l)).map(String::from).ok_or_else(|| "No stream found in that playlist file".into())
}
