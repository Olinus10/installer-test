//! Browse section: search Modrinth for extra mods and resource packs. The
//! Minecraft version and loader always come from the modpack manifest, so
//! results match the pack.
//!
//! Choosing a project only queues it (and Remove only marks a file); nothing is
//! downloaded or deleted until the user presses Install/Modify, which calls
//! `apply_changes`.
//!
//! Added content is tracked in `extra_content.json` in the installation folder.
//! Modpack updates only remove files the installer itself installed, so these
//! files survive updates.

use dioxus::prelude::*;
use isahc::AsyncReadResponseExt;
use log::{debug, error};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

use crate::installation::Installation;
use crate::modrinth::{encode, format_downloads, get_json, API};
use crate::universal::UniversalManifest;

const PAGE_SIZE: usize = 20;
const EXTRA_FILE: &str = "extra_content.json";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Mod,
    ResourcePack,
}

impl Kind {
    fn project_type(self) -> &'static str {
        match self {
            Kind::Mod => "mod",
            Kind::ResourcePack => "resourcepack",
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Kind::Mod => "mods",
            Kind::ResourcePack => "resourcepacks",
        }
    }
}

/// A file added from the Browse section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtraContent {
    project_id: String,
    title: String,
    folder: String,
    file_name: String,
}

/// A project chosen in Browse, installed with the next Install/Modify.
#[derive(Debug, Clone, PartialEq)]
pub struct QueuedProject {
    project_id: String,
    title: String,
    kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct SearchResponse {
    hits: Vec<Hit>,
    total_hits: usize,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
struct Hit {
    project_id: String,
    slug: String,
    title: String,
    description: String,
    author: String,
    downloads: u64,
    icon_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Project {
    id: String,
    slug: String,
    title: String,
}

#[derive(Debug, Deserialize)]
struct Version {
    files: Vec<VersionFile>,
    #[serde(default)]
    dependencies: Vec<Dependency>,
}

#[derive(Debug, Deserialize)]
struct VersionFile {
    url: String,
    filename: String,
    primary: bool,
}

#[derive(Debug, Deserialize)]
struct Dependency {
    project_id: Option<String>,
    dependency_type: String,
}

/// Minecraft version, loader and the projects already in the modpack.
#[derive(Clone, PartialEq)]
struct PackInfo {
    minecraft_version: String,
    loader: String,
    /// Modrinth slugs and project ids of everything the modpack installs.
    projects: HashSet<String>,
}

impl PackInfo {
    fn from_manifest(manifest: &UniversalManifest) -> Self {
        let mut projects = HashSet::new();
        for item in manifest.mods.iter().chain(&manifest.resourcepacks) {
            if item.source == "modrinth" {
                projects.insert(item.location.clone());
            } else if let Some(rest) = item.location.strip_prefix("https://cdn.modrinth.com/data/") {
                // Direct Modrinth CDN links contain the project id
                if let Some(id) = rest.split('/').next() {
                    projects.insert(id.to_string());
                }
            }
        }
        Self {
            minecraft_version: manifest.minecraft_version.clone(),
            loader: manifest.loader.r#type.clone(),
            projects,
        }
    }

    fn contains(&self, id: &str, slug: &str) -> bool {
        self.projects.contains(id) || self.projects.contains(slug)
    }
}

async fn search(pack: &PackInfo, kind: Kind, query: &str, offset: usize) -> Result<SearchResponse, String> {
    let mut facets = vec![
        format!("[\"project_type:{}\"]", kind.project_type()),
        format!("[\"versions:{}\"]", pack.minecraft_version),
    ];
    if kind == Kind::Mod {
        facets.push(format!("[\"categories:{}\"]", pack.loader));
        facets.push("[\"client_side:required\",\"client_side:optional\"]".to_string());
    }
    let index = if query.trim().is_empty() { "downloads" } else { "relevance" };
    let url = format!(
        "{}/search?query={}&facets={}&index={}&offset={}&limit={}",
        API,
        encode(query.trim()),
        encode(&format!("[{}]", facets.join(","))),
        index,
        offset,
        PAGE_SIZE
    );
    get_json(&url).await
}

/// Newest version of a project that matches the pack's Minecraft version and loader.
async fn latest_version(pack: &PackInfo, kind: Kind, project_id: &str) -> Result<Option<Version>, String> {
    let loader = match kind {
        Kind::Mod => pack.loader.as_str(),
        Kind::ResourcePack => "minecraft",
    };
    let url = format!(
        "{}/project/{}/version?loaders={}&game_versions={}",
        API,
        project_id,
        encode(&format!("[\"{}\"]", loader)),
        encode(&format!("[\"{}\"]", pack.minecraft_version))
    );
    let versions: Vec<Version> = get_json(&url).await?;
    Ok(versions.into_iter().next())
}

fn extra_file(installation: &Installation) -> PathBuf {
    installation.installation_path.join(EXTRA_FILE)
}

/// Load the added-content list, dropping entries whose file no longer exists.
pub fn load_extra(installation: &Installation) -> Vec<ExtraContent> {
    let list: Vec<ExtraContent> = std::fs::read_to_string(extra_file(installation))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let dir = installation.game_dir();
    list.into_iter()
        .filter(|e| dir.join(&e.folder).join(&e.file_name).exists())
        .collect()
}

fn save_extra(installation: &Installation, list: &[ExtraContent]) -> Result<(), String> {
    let json = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    std::fs::write(extra_file(installation), json).map_err(|e| format!("Failed to save added content list: {}", e))
}

/// Install a project plus (for mods) its required dependencies that are not
/// already in the modpack or added. Everything is resolved before anything is
/// downloaded, so a missing dependency leaves nothing half-installed.
async fn install_project(
    installation: &Installation,
    pack: &PackInfo,
    kind: Kind,
    project_id: &str,
    existing: &[ExtraContent],
) -> Result<Vec<ExtraContent>, String> {
    let mut queue = vec![project_id.to_string()];
    let mut seen = HashSet::new();
    let mut plan: Vec<(Project, VersionFile)> = Vec::new();

    while let Some(id) = queue.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let project: Project = get_json(&format!("{}/project/{}", API, id)).await?;
        let is_root = id == project_id;
        if !is_root
            && (pack.contains(&project.id, &project.slug) || existing.iter().any(|e| e.project_id == project.id))
        {
            continue;
        }
        let version = latest_version(pack, kind, &project.id).await?.ok_or_else(|| {
            let what = if is_root { "This project" } else { "A required dependency" };
            format!(
                "{} ({}) has no version for Minecraft {} / {}",
                what, project.title, pack.minecraft_version, pack.loader
            )
        })?;
        if kind == Kind::Mod {
            for dep in &version.dependencies {
                if dep.dependency_type == "required" {
                    if let Some(dep_id) = &dep.project_id {
                        queue.push(dep_id.clone());
                    }
                }
            }
        }
        let mut files = version.files;
        let index = files.iter().position(|f| f.primary).unwrap_or(0);
        if files.is_empty() {
            return Err(format!("{} has no downloadable file", project.title));
        }
        plan.push((project, files.swap_remove(index)));
    }

    let folder = installation.game_dir().join(kind.folder());
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let client = crate::build_http_client();
    let mut added = Vec::new();
    for (project, file) in plan {
        debug!("Downloading {} from {}", file.filename, file.url);
        let mut resp = client
            .get_async(file.url.as_str())
            .await
            .map_err(|e| format!("Failed to download {}: {}", project.title, e))?;
        if !resp.status().is_success() {
            return Err(format!("Failed to download {}: HTTP {}", project.title, resp.status().as_u16()));
        }
        let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
        std::fs::write(folder.join(&file.filename), bytes)
            .map_err(|e| format!("Failed to save {}: {}", file.filename, e))?;
        added.push(ExtraContent {
            project_id: project.id,
            title: project.title,
            folder: kind.folder().to_string(),
            file_name: file.filename,
        });
    }
    Ok(added)
}

/// Remove the files marked for removal and install the queued projects.
/// `tick` is called with each project's title as it finishes. Returns the
/// errors (one per project that could not be installed).
pub async fn apply_changes(
    installation: &Installation,
    manifest: &UniversalManifest,
    queued: &[QueuedProject],
    removals: &[ExtraContent],
    mut tick: impl FnMut(&str),
) -> Vec<String> {
    let pack = PackInfo::from_manifest(manifest);
    let mut list = load_extra(installation);
    let mut errors = Vec::new();

    for item in removals {
        let _ = std::fs::remove_file(installation.game_dir().join(&item.folder).join(&item.file_name));
        list.retain(|e| e != item);
    }
    for project in queued {
        if !list.iter().any(|e| e.project_id == project.project_id) {
            match install_project(installation, &pack, project.kind, &project.project_id, &list).await {
                Ok(added) => list.extend(added),
                Err(e) => {
                    error!("Failed to add {}: {}", project.title, e);
                    errors.push(format!("{}: {}", project.title, e));
                }
            }
        }
        tick(&project.title);
    }
    if let Err(e) = save_extra(installation, &list) {
        errors.push(e);
    }
    errors
}

#[component]
pub fn BrowseTab(
    universal_manifest: Option<UniversalManifest>,
    /// Content already added from Browse
    installed: Signal<Vec<ExtraContent>>,
    /// Projects to install with the next Install/Modify
    queue: Signal<Vec<QueuedProject>>,
    /// Added files to delete with the next Install/Modify
    removals: Signal<Vec<ExtraContent>>,
) -> Element {
    let Some(manifest) = universal_manifest else {
        return rsx! {
            div { class: "loading-container",
                div { class: "loading-spinner" }
                div { class: "loading-text", "Loading modpack information..." }
            }
        };
    };
    let pack = PackInfo::from_manifest(&manifest);

    let mut kind = use_signal(|| Kind::Mod);
    let mut query = use_signal(String::new);
    let mut results = use_signal(Vec::<Hit>::new);
    let mut total = use_signal(|| 0usize);
    let mut loading = use_signal(|| false);
    let mut error_msg = use_signal(|| Option::<String>::None);

    let pack_for_search = use_signal(|| pack.clone());
    let mut run_search = move |append: bool| {
        let pack = pack_for_search.peek().clone();
        let offset = if append { results.peek().len() } else { 0 };
        let q = query.peek().clone();
        let k = *kind.peek();
        loading.set(true);
        error_msg.set(None);
        spawn(async move {
            match search(&pack, k, &q, offset).await {
                Ok(resp) => {
                    total.set(resp.total_hits);
                    if append {
                        results.write().extend(resp.hits);
                    } else {
                        results.set(resp.hits);
                    }
                }
                Err(e) => {
                    error!("Modrinth search failed: {}", e);
                    error_msg.set(Some(e));
                }
            }
            loading.set(false);
        });
    };

    // Search when the section opens and whenever the content type changes
    use_effect(move || {
        kind.read();
        run_search(false);
    });

    let added_ids: HashSet<String> = installed.read().iter().map(|e| e.project_id.clone()).collect();
    let queued_ids: HashSet<String> = queue.read().iter().map(|q| q.project_id.clone()).collect();
    let has_more = results.read().len() < *total.read();

    rsx! {
        section { class: "config-section browse-tab", id: "section-browse",
            div { class: "section-divider with-title",
                span { class: "divider-title", "BROWSE MODRINTH" }
            }
            p { class: "section-description",
                "Showing {kind.read().project_type()}s for Minecraft {pack.minecraft_version}"
                if *kind.read() == Kind::Mod { " ({pack.loader})" }
                ". Chosen content is installed with the modpack and kept when it updates."
            }

            if !installed.read().is_empty() || !queue.read().is_empty() {
                div { class: "browse-added",
                    h3 { class: "browse-added-title", "Added from Browse" }
                    for item in installed.read().clone() {
                        {
                            let marked = removals.read().contains(&item);
                            rsx! {
                                div {
                                    class: if marked { "browse-added-item marked" } else { "browse-added-item" },
                                    key: "{item.folder}/{item.file_name}",
                                    span { class: "browse-added-name", "{item.title}" }
                                    span { class: "browse-added-file",
                                        if marked { "Removed when you press Modify" } else { "{item.folder}/{item.file_name}" }
                                    }
                                    button {
                                        class: if marked { "browse-remove-button undo" } else { "browse-remove-button" },
                                        onclick: move |_| {
                                            let item = item.clone();
                                            removals.with_mut(|list| {
                                                if list.contains(&item) {
                                                    list.retain(|e| *e != item);
                                                } else {
                                                    list.push(item);
                                                }
                                            });
                                        },
                                        if marked { "Undo" } else { "Remove" }
                                    }
                                }
                            }
                        }
                    }
                    for project in queue.read().clone() {
                        div { class: "browse-added-item queued", key: "queued-{project.project_id}",
                            span { class: "browse-added-name", "{project.title}" }
                            span { class: "browse-added-file", "Installed when you press Install" }
                            button {
                                class: "browse-remove-button",
                                onclick: move |_| queue.with_mut(|list| list.retain(|q| q.project_id != project.project_id)),
                                "Cancel"
                            }
                        }
                    }
                }
            }

            div { class: "browse-controls",
                div { class: "browse-kind",
                    button {
                        class: if *kind.read() == Kind::Mod { "browse-kind-button active" } else { "browse-kind-button" },
                        onclick: move |_| kind.set(Kind::Mod),
                        "Mods"
                    }
                    button {
                        class: if *kind.read() == Kind::ResourcePack { "browse-kind-button active" } else { "browse-kind-button" },
                        onclick: move |_| kind.set(Kind::ResourcePack),
                        "Resource Packs"
                    }
                }
                div { class: "feature-filter-container browse-search",
                    input {
                        class: "feature-filter",
                        placeholder: "Search Modrinth...",
                        value: "{query}",
                        oninput: move |evt| query.set(evt.value()),
                        onkeydown: move |evt| {
                            if evt.key() == Key::Enter {
                                run_search(false);
                            }
                        },
                    }
                }
                button {
                    class: "browse-search-button",
                    disabled: *loading.read(),
                    onclick: move |_| run_search(false),
                    "Search"
                }
            }

            if let Some(e) = error_msg.read().clone() {
                div { class: "error-notification",
                    div { class: "error-message", "{e}" }
                    button { class: "error-close", onclick: move |_| error_msg.set(None), "×" }
                }
            }

            div { class: "browse-results",
                for hit in results.read().clone() {
                    div { class: "browse-result", key: "{hit.project_id}",
                        if let Some(icon) = &hit.icon_url {
                            img { class: "browse-result-icon", src: "{icon}", alt: "" }
                        } else {
                            div { class: "browse-result-icon" }
                        }
                        div { class: "browse-result-info",
                            div { class: "browse-result-title",
                                {
                                    let url = format!("https://modrinth.com/{}/{}", kind.read().project_type(), hit.slug);
                                    rsx! {
                                        span {
                                            class: "browse-result-link",
                                            title: "Open on Modrinth",
                                            onclick: move |_| { let _ = open::that(&url); },
                                            "{hit.title}"
                                        }
                                    }
                                }
                                span { class: "browse-result-author", " by {hit.author}" }
                            }
                            div { class: "browse-result-description", "{hit.description}" }
                            div { class: "browse-result-downloads", "{format_downloads(hit.downloads)} downloads" }
                        }
                        if pack.contains(&hit.project_id, &hit.slug) {
                            span { class: "browse-result-state", "In modpack" }
                        } else if added_ids.contains(&hit.project_id) {
                            span { class: "browse-result-state", "Installed" }
                        } else if queued_ids.contains(&hit.project_id) {
                            button {
                                class: "browse-add-button queued",
                                title: "Click to remove from the queue",
                                onclick: move |_| queue.with_mut(|list| list.retain(|q| q.project_id != hit.project_id)),
                                "Queued"
                            }
                        } else {
                            button {
                                class: "browse-add-button",
                                onclick: move |evt| {
                                    crate::gui::fly_to_install(&evt, "green");
                                    let project = QueuedProject {
                                        project_id: hit.project_id.clone(),
                                        title: hit.title.clone(),
                                        kind: *kind.peek(),
                                    };
                                    queue.with_mut(|list| list.push(project));
                                },
                                "Install"
                            }
                        }
                    }
                }

                if *loading.read() {
                    div { class: "loading-container",
                        div { class: "loading-spinner" }
                    }
                } else if results.read().is_empty() && error_msg.read().is_none() {
                    div { class: "no-search-results", "Nothing found." }
                } else if has_more {
                    button {
                        class: "browse-more-button",
                        onclick: move |_| run_search(true),
                        "Load more"
                    }
                }
            }
        }
    }
}
