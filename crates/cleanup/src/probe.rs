//! Asks tools what they hold, for storage that file names alone can't explain. Read-only.

use crate::findings::{dev, tidy, Act, Group, Item, Risk};
use crate::Env;
use serde_json::Value;
use std::collections::HashMap;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(20);

pub fn probe(groups: &mut Vec<Group>, env: &Env) {
    let ask = |tool: &str, args: &[&str]| env.run(tool, args.iter().copied(), LIMIT).ok().filter(|o| o.ok).map(|o| o.stdout);
    let has = |k: &str| groups.iter().any(|g| g.key == k);
    let xcode = has("sim") || has("xcode");
    let (sim, docker, rustup, ollama) = (has("sim"), has("docker"), has("rustup"), has("ollama"));

    std::thread::scope(|s| {
        let devices = s.spawn(|| sim.then(|| ask("xcrun", &["simctl", "list", "devices", "-j"])).flatten());
        let runtimes = s.spawn(|| xcode.then(|| ask("xcrun", &["simctl", "runtime", "list", "-j"])).flatten());
        let df = s.spawn(|| docker.then(|| ask("docker", &["system", "df", "--format", "{{json .}}"])).flatten());
        let default = s.spawn(|| rustup.then(|| ask("rustup", &["default"])).flatten());
        let models = s.spawn(|| ollama.then(|| ask("ollama", &["list"])).flatten());
        let (devices, runtimes, df, default, models) = (devices.join().ok().flatten(), runtimes.join().ok().flatten(), df.join().ok().flatten(), default.join().ok().flatten(), models.join().ok().flatten());

        for g in groups.iter_mut() {
            match g.key {
                "sim" => label_devices(g, devices.as_deref()),
                "docker" => docker_items(g, df.as_deref()),
                "rustup" => toolchains(g, default.as_deref()),
                "ollama" => ollama_items(g, models.as_deref(), env),
                _ => {}
            }
            for i in &mut g.items {
                if let Act::Tool { tool, .. } = i.act {
                    if env.find(tool).is_none() {
                        i.blocked = Some(format!("{tool} wasn't found on this Mac"));
                    }
                } else if matches!(i.act, Act::Cargo { .. }) && env.find("cargo").is_none() {
                    i.blocked = Some("cargo wasn't found on this Mac".into());
                }
            }
        }
        if let Some(g) = runtimes.and_then(|j| runtime_group(&j)) {
            groups.push(g);
        }
    });
    tidy(groups);
}

fn act(tool: &'static str, args: &[&str]) -> Act {
    Act::Tool { tool, args: args.iter().map(|a| a.to_string()).collect() }
}

pub(crate) fn item(key: String, label: String, size: u64, act: Act) -> Item {
    Item { key, id: None, path: String::new(), label: Some(label), size, age_days: None, note: None, blocked: None, set: None, on: false, act }
}

fn label_devices(g: &mut Group, json: Option<&str>) {
    let json: Value = json.and_then(|j| serde_json::from_str(j).ok()).unwrap_or_default();
    let mut known = HashMap::new();
    for (runtime, list) in json["devices"].as_object().into_iter().flatten() {
        let os = runtime.rsplit('.').next().unwrap_or("").replacen('-', " ", 1).replace('-', ".");
        for d in list.as_array().into_iter().flatten() {
            if let (Some(id), Some(name)) = (d["udid"].as_str(), d["name"].as_str()) {
                known.insert(id.to_string(), (format!("{name}, {os}"), d["state"] == "Shutdown"));
            }
        }
    }
    for i in &mut g.items {
        let udid = i.path.rsplit('/').next().unwrap_or("").to_string();
        match known.remove(&udid) {
            Some((label, off)) => {
                i.label = Some(label);
                i.act = act("xcrun", &["simctl", "delete", &udid]);
                i.blocked = (!off).then(|| "Running now".into());
            }
            None => i.blocked = Some("Xcode doesn't list this simulator".into()),
        }
    }
}

fn runtime_group(json: &str) -> Option<Group> {
    let json: Value = serde_json::from_str(json).ok()?;
    let mut g = dev("simruntime", "Simulator versions", "Xcode downloads a version again if you need it", "xcrun simctl runtime delete", Risk::Review).group();
    for (id, r) in json.as_object()? {
        let platform = r["platformIdentifier"].as_str().unwrap_or("");
        let os = [("iphone", "iOS"), ("watch", "watchOS"), ("appletv", "tvOS"), ("xr", "visionOS")].iter().find(|(p, _)| platform.contains(p)).map_or("Simulator", |p| p.1);
        let label = format!("{os} {} ({})", r["version"].as_str()?, r["build"].as_str().unwrap_or("?"));
        let mut i = item(format!("simruntime:{id}"), label, r["sizeBytes"].as_u64().unwrap_or(0), act("xcrun", &["simctl", "runtime", "delete", id]));
        i.note = Some(r["lastUsedAt"].as_str().map_or("No record of use".into(), |t| format!("Last used {}", t.get(..10).unwrap_or(t))));
        i.blocked = (r["deletable"] != true).then(|| "Xcode doesn't allow removing this one".into());
        g.items.push(i);
    }
    (!g.items.is_empty()).then_some(g)
}

fn docker_items(g: &mut Group, df: Option<&str>) {
    let Some(df) = df else {
        for i in &mut g.items {
            i.blocked = Some("Start Docker, then scan again to see what can be cleaned".into());
        }
        return;
    };
    let mut items = Vec::new();
    for line in df.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let (size, spare) = (parse_size(&text("Size")), parse_size(&text("Reclaimable")));
        items.push(match text("Type").as_str() {
            "Build Cache" => Item { note: Some("Rebuilt by your next docker build".into()), ..item("docker:build".into(), "Build cache".into(), spare, act("docker", &["builder", "prune", "--force"])) },
            "Images" => Item { note: Some("Every image no container uses, including ones you built".into()), ..item("docker:images".into(), "Unused images".into(), spare, act("docker", &["image", "prune", "--all", "--force"])) },
            t @ ("Containers" | "Local Volumes") => Item { blocked: Some("Shown only. Can hold your data".into()), ..item(format!("docker:{t}"), t.replace("Local V", "V"), size, Act::None) },
            _ => continue,
        });
    }
    if !items.is_empty() {
        g.items = items;
    }
}

fn toolchains(g: &mut Group, default: Option<&str>) {
    let default = default.and_then(|d| d.split_whitespace().next());
    for i in &mut g.items {
        let name = i.path.rsplit('/').next().unwrap_or("").to_string();
        i.act = act("rustup", &["toolchain", "uninstall", &name]);
        i.blocked = match default {
            None => Some("Couldn't ask rustup which toolchain is the default".into()),
            Some(d) if d == name => Some("Your default toolchain".into()),
            _ => None,
        };
        i.label = Some(name);
    }
}

fn ollama_items(g: &mut Group, list: Option<&str>, env: &Env) {
    let app = [env.home.join("Applications/Ollama.app"), "/Applications/Ollama.app".into()].iter().any(|p| p.exists());
    if env.find("ollama").is_none() && !app {
        for i in &mut g.items {
            i.act = Act::Trash(crate::policy::Bin::Ollama);
            i.blocked = None;
            i.note = Some("Ollama isn't installed, so this moves the folder to Trash".into());
        }
        return;
    }
    let models: Vec<Item> = list.unwrap_or("").lines().skip(1).filter_map(|l| {
        // NAME  ID  SIZE UNIT  MODIFIED
        let f: Vec<&str> = l.split_whitespace().collect();
        let name = f.first().filter(|n| !n.starts_with('-'))?;
        Some(item(format!("ollama:{name}"), name.to_string(), parse_size(&format!("{}{}", f.get(2)?, f.get(3)?)), act("ollama", &["rm", name])))
    }).collect();
    if models.is_empty() {
        for i in &mut g.items {
            i.blocked = Some("Open Ollama, then scan again to choose models".into());
        }
    } else {
        g.items = models;
    }
}

/// Reads "21.65GB" or "9.173GB (58%)".
fn parse_size(s: &str) -> u64 {
    let s = s.split('(').next().unwrap_or("").trim();
    let at = s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len());
    let unit = match s[at..].to_uppercase().as_str() { "TB" => 1e12, "GB" => 1e9, "MB" => 1e6, "KB" => 1e3, _ => 1.0 };
    (s[..at].trim().parse::<f64>().unwrap_or(0.0) * unit) as u64
}

#[cfg(test)]
mod tests {
    use super::parse_size;
    #[test]
    fn sizes() {
        assert_eq!(parse_size("9.5GB (58%)"), 9_500_000_000);
        assert_eq!(parse_size("12MB (0%)"), 12_000_000);
        assert_eq!(parse_size("16kB"), 16_000);
        assert_eq!(parse_size("0B"), 0);
        assert_eq!(parse_size(""), 0);
    }
}
