//! Small Modrinth API helpers shared by the Browse and Features tabs.

use isahc::AsyncReadResponseExt;
use log::warn;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

use crate::universal::UniversalManifest;

pub const API: &str = "https://api.modrinth.com/v2";
const API_V3: &str = "https://api.modrinth.com/v3";

/// Percent-encode a query-string value.
pub fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{:02X}", b),
        })
        .collect()
}

pub async fn get_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T, String> {
    let client = crate::build_http_client();
    let mut resp = client
        .get_async(url)
        .await
        .map_err(|e| format!("Could not reach Modrinth: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("Modrinth returned HTTP {}", resp.status().as_u16()));
    }
    let text = resp.text().await.map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("Unexpected response from Modrinth: {}", e))
}

fn id_list(ids: &[String]) -> String {
    encode(&serde_json::to_string(ids).unwrap_or_default())
}

/// What the Features tab shows for a Modrinth-hosted feature.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectInfo {
    pub url: String,
    pub icon_url: Option<String>,
    pub downloads: u64,
    /// Organization name or project owner, with a link to their Modrinth page
    pub author: Option<(String, String)>,
}

#[derive(Deserialize)]
struct Project {
    id: String,
    slug: String,
    project_type: String,
    icon_url: Option<String>,
    downloads: u64,
    team: String,
    organization: Option<String>,
}

#[derive(Deserialize)]
struct TeamMember {
    team_id: String,
    role: String,
    user: User,
}

#[derive(Deserialize)]
struct User {
    username: String,
}

#[derive(Deserialize)]
struct Organization {
    id: String,
    slug: String,
    name: String,
}

/// Modrinth project (slug or id) of a manifest item, if it is hosted on Modrinth.
fn project_key(source: &str, location: &str) -> Option<String> {
    if source == "modrinth" {
        // The batch endpoint matches slugs case-sensitively; Modrinth slugs are lowercase
        Some(location.to_lowercase())
    } else {
        location
            .strip_prefix("https://cdn.modrinth.com/data/")
            .and_then(|rest| rest.split('/').next())
            .map(str::to_string)
    }
}

// Session cache: manifest item id -> info
static CACHE: LazyLock<Mutex<HashMap<String, ProjectInfo>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Modrinth info for every Modrinth-hosted mod, shader and resource pack in the
/// manifest, keyed by the item's id. Uses three requests (projects, teams,
/// organizations) and caches the result for the session.
pub async fn project_info(manifest: &UniversalManifest) -> HashMap<String, ProjectInfo> {
    let items: Vec<(String, String)> = manifest
        .mods
        .iter()
        .chain(&manifest.shaderpacks)
        .chain(&manifest.resourcepacks)
        .filter_map(|c| project_key(&c.source, &c.location).map(|key| (c.id.clone(), key)))
        .collect();

    let cached = CACHE.lock().unwrap().clone();
    let missing: Vec<String> = items
        .iter()
        .filter(|(id, _)| !cached.contains_key(id))
        .map(|(_, key)| key.clone())
        .collect();
    if missing.is_empty() {
        return cached;
    }

    let projects: Vec<Project> = match get_json(&format!("{}/projects?ids={}", API, id_list(&missing))).await {
        Ok(p) => p,
        Err(e) => {
            warn!("Could not load Modrinth info for features: {}", e);
            return cached;
        }
    };

    let teams: Vec<Vec<TeamMember>> = get_json(&format!(
        "{}/teams?ids={}",
        API,
        id_list(&projects.iter().map(|p| p.team.clone()).collect::<Vec<_>>())
    ))
    .await
    .unwrap_or_default();
    // Teams come back in no particular order: match them by team id
    let owners: HashMap<String, String> = teams
        .iter()
        .filter_map(|team| {
            let owner = team.iter().find(|m| m.role == "Owner").or_else(|| team.first())?;
            Some((owner.team_id.clone(), owner.user.username.clone()))
        })
        .collect();

    let org_ids: Vec<String> = projects.iter().filter_map(|p| p.organization.clone()).collect();
    let orgs: HashMap<String, Organization> = if org_ids.is_empty() {
        HashMap::new()
    } else {
        get_json::<Vec<Organization>>(&format!("{}/organizations?ids={}", API_V3, id_list(&org_ids)))
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|o| (o.id.clone(), o))
            .collect()
    };

    let mut cache = CACHE.lock().unwrap();
    for (item_id, key) in &items {
        let Some(p) = projects.iter().find(|p| &p.slug == key || &p.id == key) else {
            continue;
        };
        let author = match p.organization.as_ref().and_then(|o| orgs.get(o)) {
            Some(org) => Some((org.name.clone(), format!("https://modrinth.com/organization/{}", org.slug))),
            None => owners
                .get(&p.team)
                .map(|name| (name.clone(), format!("https://modrinth.com/user/{}", name))),
        };
        cache.insert(
            item_id.clone(),
            ProjectInfo {
                url: format!("https://modrinth.com/{}/{}", p.project_type, p.slug),
                icon_url: p.icon_url.clone(),
                downloads: p.downloads,
                author,
            },
        );
    }
    cache.clone()
}

pub fn format_downloads(n: u64) -> String {
    match n {
        n if n >= 1_000_000 => format!("{:.1}M", n as f64 / 1_000_000.0),
        n if n >= 1_000 => format!("{:.1}K", n as f64 / 1_000.0),
        n => n.to_string(),
    }
}
