use dioxus::prelude::*;
use std::panic;
use std::path::PathBuf;
use modal::ModalContext;
use modal::Modal; 
use log::{debug, error, warn};

use crate::Installation;
use crate::CachedHttpClient;
use crate::changelog::Changelog as ChangelogData;
use crate::universal::ManifestError;
use crate::launcher::FeaturesTab;
use crate::launcher::PerformanceTab;

mod modal;


#[component]
fn BackgroundParticles() -> Element {
    rsx! {
        div { class: "particles-container",
            // Basic floating particles - simplified to only circles
            for i in 0..30 {
                {
                    let size = 2 + (i % 6); // Size variation
                    let delay = (i as f32) * 0.4; // Staggered delays
                    let duration = 8.0 + (i % 10) as f32; // Duration variation
                    let left = 5 + (i * 3) % 90; // Better distribution
                    
                    // Simplified particle classes - only basic and glow
                    let particle_class = match i % 3 {
                        0 => "particle glow",
                        1 => "particle subtle",
                        _ => "particle",
                    };
                    
                    // Simpler animations - just float
                    let animation = match i % 2 {
                        0 => "float",
                        _ => "float-horizontal",
                    };
                    
                    rsx! {
                        div {
                            class: "{particle_class}",
                            style: "width: {size}px; height: {size}px; left: {left}%; 
                                bottom: -50px; opacity: {0.2 + (i % 3) as f32 * 0.15}; 
                                animation: {animation} {duration}s ease-in-out infinite {delay}s;"
                        }
                    }
                }
            }
            
            // Add some larger ambient orbs
            for i in 30..40 {
                {
                    let size = 12 + (i % 8);
                    let delay = (i as f32) * 1.5;
                    let duration = 20.0 + (i % 12) as f32;
                    let left = 10 + (i * 8) % 80;
                    let opacity = 0.1 + (i % 2) as f32 * 0.1;
                    
                    rsx! {
                        div {
                            class: "particle glow",
                            style: "width: {size}px; height: {size}px; left: {left}%; 
                                bottom: -80px; opacity: {opacity}; 
                                animation: float {duration}s ease-in-out infinite {delay}s;"
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn ErrorNotification(
    message: String,
    on_close: EventHandler<MouseEvent>,
) -> Element {
    rsx! {
        div { class: "error-notification",
            div { class: "error-message", "{message}" }
            button { 
                class: "error-close",
                onclick: move |evt| on_close.call(evt),
                "×"
            }
        }
    }
}

#[component]
fn ManifestErrorDisplay(
    error: String,
    error_type: String,
    file_name: String,
    onclose: EventHandler<MouseEvent>,
    onreport: EventHandler<MouseEvent>,
) -> Element {
    let formatted_error = format_error_message(&error);
    
    rsx! {
        // Use the correct class names that match your CSS
        div { class: "error-syntax-overlay",
            div { class: "error-syntax-container",
                div { class: "error-syntax-header",
                    h2 { "{error_type} Error" }
                    button { 
                        class: "close-button",
                        onclick: move |evt| onclose.call(evt),
                        "×"
                    }
                }
                
                div { class: "error-syntax-content",
                    div { class: "error-syntax-message",
                        "There was a problem loading the {file_name} file. This could be due to:"
                    }
                    
                    ul { class: "error-reasons",
                        li { "A network connection issue" }
                        li { "A formatting problem in the file" }
                        li { "Missing or invalid data in the file" }
                    }
                    
                    div { class: "error-syntax-details",
                        "{formatted_error}"
                    }
                    
                    p { class: "error-help",
                        "Please copy these error details and report this issue so we can fix it."
                    }
                }
                
                div { class: "error-syntax-footer",
                    button { 
                        class: "cancel-button",
                        onclick: move |evt| onclose.call(evt),
                        "CLOSE"
                    }
                    
                    button { 
                        class: "retry-button",
                        onclick: move |evt| onreport.call(evt),
                        "REPORT ISSUE"
                    }
                    
                    button { 
                        class: "secondary-button",
                        onclick: move |_| {
                            // This would need to be implemented in your system
                            // Typically using web_sys::clipboard in WASM
                            debug!("Copying error to clipboard");
                        },
                        "COPY ERROR DETAILS"
                    }
                }
            }
        }
    }
}

// 2. Add a utility function to format error messages in a user-friendly way
fn format_error_message(error: &str) -> String {
    // Extract the most useful information from the error message
    
    if error.contains("failed to deserialize") || error.contains("missing field") {
        // Handle deserialization errors
        if let Some(field_name) = extract_field_name(error) {
            return format!("Problem with field: '{}'\n\nFull error: {}", field_name, error);
        }
    } else if error.contains("expected value") && error.contains("true") {
        return format!("Boolean value error: JSON requires lowercase 'true' and 'false'.\n\nFull error: {}", error);
    } else if error.contains("HTTP 404") {
        return format!("File not found (404). The file may have moved or been renamed.\n\nFull error: {}", error);
    } else if error.to_lowercase().contains("unexpected character") {
        return format!("JSON syntax error. There may be a missing comma, quote, or bracket.\n\nFull error: {}", error);
    }
    
    // Default case - return the original error
    error.to_string()
}

// Extract field name from deserialization errors
fn extract_field_name(error: &str) -> Option<String> {
    // Try to extract field name from common error patterns
    let patterns = [
        "missing field `", 
        "unknown field `",
        "invalid type for field `"
    ];
    
    for pattern in patterns {
        if let Some(start) = error.find(pattern) {
            let start_pos = start + pattern.len();
            if let Some(end) = error[start_pos..].find('`') {
                return Some(error[start_pos..(start_pos + end)].to_string());
            }
        }
    }
    
    None
}

fn open_url(url: &str) -> Result<(), String> {
    open::that(url).map_err(|e| format!("Failed to open URL: {}", e))
}

#[component]
fn ChangelogSection(changelog: Option<ChangelogData>) -> Element {
    let mut show_all = use_signal(|| false);
    
    match changelog {
        Some(changelog_data) if !changelog_data.entries.is_empty() => {
            let display_count = if *show_all.read() { changelog_data.entries.len() } else { 3 };
            
            rsx! {
                div { class: "changelog-container",
                    div { class: "section-divider with-title", 
                        span { class: "divider-title", "LATEST CHANGES" }
                    }
                    
                    div { class: "changelog-entries",
                        for (index, entry) in changelog_data.entries.iter().enumerate().take(display_count) {
                            div { 
                                class: "changelog-entry",
                                "data-importance": "{entry.importance.clone().unwrap_or_else(|| String::from(\"normal\"))}",
                                
                                div { class: "changelog-header",
                                    h3 { class: "changelog-title", "{entry.title}" }
                                    
                                    if let Some(version) = &entry.version {
                                        span { class: "changelog-version", "v{version}" }
                                    }
                                    
                                    if let Some(date) = &entry.date {
                                        span { class: "changelog-date", "{date}" }
                                    }
                                }
                                
                                div { 
                                    class: "changelog-content",
                                    dangerous_inner_html: "{entry.contents}"
                                }
                                
                                if index < display_count - 1 {
                                    div { class: "entry-divider" }
                                }
                            }
                        }
                        
                        if changelog_data.entries.len() > 3 {
                            div { class: "view-all-changes",
                                button { 
                                    class: "view-all-button",
onclick: move |_| {
    let current_state = *show_all.read();
    show_all.set(!current_state);
},
                                    if *show_all.read() {
                                        "Show Less"
                                    } else {
                                        {format!("View {} More Changes", changelog_data.entries.len() - 3)}
                                    }
                                }
                            }
                        }
                    }
                }
            }
        },
        _ => {
            rsx! { Fragment {} }
        }
    }
}

// Add this new component for the footer with Discord button
#[component]
fn Footer(changelog: Option<ChangelogData>) -> Element {
    // Get footer button config from changelog or use defaults
    let footer_button = if let Some(changelog_data) = &changelog {
        if let Some(config) = &changelog_data.homepage_config {
            &config.footer_button
        } else {
            &crate::changelog::FooterButton::default()
        }
    } else {
        &crate::changelog::FooterButton::default()
    };

    rsx! {
        footer { class: "modern-footer",
            div { class: "footer-info",
                div { class: "footer-section",
                    p { class: "footer-text", 
                        "Modpacks and installer made by the Overhaul Team"
                    }
                }
                
                div { class: "footer-divider" }
                
                div { class: "footer-section",
                    p { class: "copyright", "© 2023-2025 Majestic Overhaul. CC BY-NC-SA 4.0." }
                }
            }
            
            // Dynamic footer button
            a {
                class: "footer-action-button install",
                href: "{footer_button.link}",
                target: "_blank",
                rel: "noopener noreferrer",
                style: "text-decoration: none;",
                
                "{footer_button.text}"
            }
        }
    }
}

// Home Page component with redundancy removed
#[component]
fn HomePage(
    installations: Signal<Vec<Installation>>,
    error_signal: Signal<Option<String>>,
    changelog: Signal<Option<ChangelogData>>,
    current_installation_id: Signal<Option<String>>,
) -> Element {
    // State for the installation creation dialog
    let mut show_creation_dialog = use_signal(|| false);
    
    // Check if this is the first time (no installations)
    let has_installations = !installations().is_empty();
    
    rsx! {
        div { class: "home-container home-page",
            // Error notification if any
            if let Some(error) = error_signal() {
                ErrorNotification {
                    message: error,
                    on_close: move |_| {
                        error_signal.set(None);
                    }
                }
            }
            
            if has_installations {
                // Regular home page with installations
                
                // Statistics display - pass changelog data
                StatisticsDisplay { changelog: changelog() }
                
                // Section divider for installations
                div { class: "section-divider with-title", 
                    span { class: "divider-title", "YOUR INSTALLATIONS" }
                }
                
                // Grid of installation cards
                div { class: "installations-grid",
                    // Existing installation cards
                    for installation in installations() {
                        {
                            let installation_id = installation.id.clone();
                            rsx! {
                                InstallationCard { 
                                    installation: installation.clone(),
                                    onclick: move |_| {
                                        debug!("Clicked installation: {}", installation_id);
                                        current_installation_id.set(Some(installation_id.clone()));
                                    }
                                }
                            }
                        }
                    }
                    
                    // Create new installation card
                    div { 
                        class: "installation-card new-installation",
                        onclick: move |_| show_creation_dialog.set(true),
                        
                        div { class: "installation-card-content", 
                            div { class: "installation-card-icon", "+" }
                            h3 { "Create New Installation" }
                            p { "Set up a new Wynncraft experience" }
                        }
                    }
                }
            } else {
                // First-time user experience
                div { class: "welcome-container first-time",
                    h1 { "Welcome to the MAJESTIC OVERHAUL" }
                    p { "Optimized performance and improved visuals!" }
                    
                    // Statistics for first-time users too - pass changelog data
                    StatisticsDisplay { changelog: changelog() }
                    
                    button {
                        class: "main-install-button",
                        onclick: move |_| {
                            show_creation_dialog.set(true);
                        },
                        "Get Started"
                    }
                }
            }
            
            // Recent changes section
            ChangelogSection { changelog: changelog() }
            
            // Footer with dynamic data - pass changelog data
            Footer { changelog: changelog() }
            
            // Installation creation dialog
            if *show_creation_dialog.read() {
                SimplifiedInstallationWizard {
                    onclose: move |_| {
                        show_creation_dialog.set(false);
                    },
                    oncreate: move |new_installation: Installation| {
                        // Add the new installation to the list
                        installations.with_mut(|list| {
                            list.insert(0, new_installation.clone());
                        });
                        
                        // Close the dialog
                        show_creation_dialog.set(false);
                        
                        // Set the current installation to navigate to the installation page
                        current_installation_id.set(Some(new_installation.id));
                    }
                }
            }
        }
    }
}

#[component]
fn InstallationCard(
    installation: Installation,
    onclick: EventHandler<String>,
) -> Element {
    // Clone the ID for event handlers
    let installation_id = installation.id.clone();

    rsx! {
        div { 
            class: "installation-card",
            "data-id": "{installation.id}",
            
            div { class: "installation-card-header",
                h3 { "{installation.name}" }
                
                if installation.update_available {
                    span { 
                        class: "update-badge", 
                        if installation.preset_update_available && !installation.update_available {
                            "Preset Update"
                        } else if !installation.preset_update_available && installation.update_available {
                            "Modpack Update"  
                        } else {
                            "Updates Available"
                        }
                    }
                }
            }
            
            div { class: "installation-card-details",
                div { class: "detail-item",
                    span { class: "detail-label", "Minecraft:" }
                    span { class: "detail-value", "{installation.minecraft_version}" }
                }
                
                div { class: "detail-item",
                    span { class: "detail-label", "Loader:" }
                    span { class: "detail-value", "{installation.loader_type} {installation.loader_version}" }
                }
                div { class: "detail-item memory-detail",
                    span { class: "detail-label", "Memory:" }
                    span { class: "detail-value", "{installation.memory_allocation} MB" }
                }
            }
            
            div { class: "installation-card-actions",
                button {
                    class: "manage-button",
                    onclick: move |evt| {
                        evt.stop_propagation();
                        onclick.call(installation_id.clone());
                    },
                    "Manage"
                }
            }
        }
    }
}

// Statistics display component
#[component]
fn StatisticsDisplay(changelog: Option<ChangelogData>) -> Element {
    // Get stats from changelog or use defaults
    let stats = if let Some(changelog_data) = &changelog {
        if let Some(config) = &changelog_data.homepage_config {
            &config.stats
        } else {
            // Use default stats if no config present
            &crate::changelog::HomePageStats::default()
        }
    } else {
        &crate::changelog::HomePageStats::default()
    };

    rsx! {
        div { class: "stats-container",
            div { class: "stat-item",
                span { class: "stat-value", "{stats.stat1_value}" }
                span { class: "stat-label", "{stats.stat1_label}" }
            }
            div { class: "stat-item",
                span { class: "stat-value", "{stats.stat2_value}" }
                span { class: "stat-label", "{stats.stat2_label}" } 
            }
            div { class: "stat-item",
                span { class: "stat-value", "{stats.stat3_value}" }
                span { class: "stat-label", "{stats.stat3_label}" }
            }
        }
    }
}

// Fixed: Combined and unified this struct to remove duplication
#[derive(PartialEq, Props, Clone)]
pub struct InstallationCreationProps {
    pub onclose: EventHandler<()>,
    pub oncreate: EventHandler<Installation>,
}

/// Ask for the root folder of a MultiMC-based launcher; returns "custom-<dir>".
fn pick_launcher_folder(error: &mut Signal<Option<String>>) -> Option<String> {
    let path = rfd::FileDialog::new()
        .set_title("Choose the folder of your MultiMC-based launcher (the one containing 'instances')")
        .set_directory(crate::get_app_data())
        .pick_folder()?;
    if !path.join("instances").is_dir() {
        error.set(Some("That folder has no 'instances' folder, so it isn't a MultiMC-based launcher folder.".to_string()));
        return None;
    }
    Some(format!("custom-{}", path.to_string_lossy()))
}

/// Subfolder of `parent` to install a custom folder installation into, named
/// after the installation and not clashing with anything already there.
fn install_subfolder(parent: &str, name: &str) -> PathBuf {
    let clean: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let base = match clean.trim() {
        "" => "Wynncraft Overhaul".to_string(),
        trimmed => trimmed.to_string(),
    };
    let parent = PathBuf::from(parent);
    let mut candidate = parent.join(&base);
    let mut n = 2;
    while candidate.exists() {
        candidate = parent.join(format!("{} ({})", base, n));
        n += 1;
    }
    candidate
}

/// Ask for a folder to put custom folder installations in; returns "folder-<dir>".
fn pick_install_folder() -> Option<String> {
    let path = rfd::FileDialog::new()
        .set_title("Choose where to create the installation folder")
        .pick_folder()?;
    Some(format!("folder-{}", path.to_string_lossy()))
}

#[component]
pub fn SimplifiedInstallationWizard(props: InstallationCreationProps) -> Element {
    // State for installation name only
    let mut name = use_signal(|| "My Wynncraft Installation".to_string());
    let mut installation_error = use_signal(|| Option::<String>::None);
    let mut manifest_error = use_signal(|| Option::<ManifestError>::None);
    
    // Character limit for installation names
    const MAX_NAME_LENGTH: usize = 15;
    
    // Suggested names based on existing installations count
    let app_props = use_context::<AppProps>();
    let installations = app_props.installations;

    // Install location, stored as the installation's launcher_type:
    // "vanilla", "multimc-<launcher>", "custom-<launcher dir>" or "folder-<dir>"
    let vanilla_found = crate::get_minecraft_folder().is_dir();
    let launchers_found: Vec<(String, &str)> = [("PrismLauncher", "Prism Launcher"), ("MultiMC", "MultiMC")]
        .into_iter()
        .filter(|(dir, _)| crate::get_multimc_folder(dir).is_ok())
        .map(|(dir, label)| (format!("multimc-{}", dir), label))
        .collect();
    let first_launcher = launchers_found.first().map(|(value, _)| value.clone());
    let last_used = app_props.config.launcher.clone();
    let config_path = app_props.config_path.clone();
    let mut location = use_signal(move || {
        // Reuse the last choice if it still works (never a custom folder: one folder per install)
        if !last_used.starts_with("folder") && crate::get_launcher(&last_used).is_ok()
            && (last_used != "vanilla" || vanilla_found)
        {
            last_used
        } else if vanilla_found {
            "vanilla".to_string()
        } else {
            first_launcher.clone().unwrap_or_default()
        }
    });
    let location_kind = {
        let l = location.read();
        if l.starts_with("folder-") {
            "folder"
        } else if l.starts_with("multimc-") || l.starts_with("custom-") {
            "launcher"
        } else if l.as_str() == "vanilla" {
            "vanilla"
        } else {
            ""
        }
    };
    // Folder part of a custom launcher folder / custom install folder choice
    let location_path = location.read().splitn(2, '-').nth(1).unwrap_or_default().to_string();
    let install_folder_preview = install_subfolder(&location_path, name.read().trim()).display().to_string();
    let installation_count = installations.len() + 1;
    let suggested_names = vec![
        format!("Overhaul {}", installation_count),
        format!("Wynncraft {}", installation_count),
        format!("Majestic {}", installation_count),
        "My Overhaul".to_string(),
        "Custom Build".to_string(),
        "Wynn Go Brrr".to_string(),
    ];
    
    // Set default name based on count
    use_effect(move || {
        if *name.read() == "My Wynncraft Installation" {
            name.set(format!("Overhaul {}", installation_count));
        }
    });
    
    // Resource for universal manifest with better error handling
    let manifest_error_clone = manifest_error.clone();
    let universal_manifest = use_resource(move || {
        let mut manifest_error = manifest_error_clone.clone();
        async move {
            debug!("Loading universal manifest...");
            // Live builds use the CDN (avoids GitHub rate limits); tester builds read
            // GitHub directly so manifest edits show up without CDN caching.
            let cdn_url = "https://cdn.jsdelivr.net/gh/Wynncraft-Overhaul/majestic-overhaul@latest/universal.json";
            let url = if cfg!(feature = "tester") { None } else { Some(cdn_url) };
            match crate::universal::load_universal_manifest(&crate::CachedHttpClient::new(), url).await {
                Ok(manifest) => {
                    debug!("Successfully loaded universal manifest: {}", manifest.name);
                    Some(manifest)
                },
                Err(e) => {
                    error!("Failed to load universal manifest: {}", e);
                    spawn(async move {
                        manifest_error.set(Some(e.clone()));
                    });
                    None
                }
            }
        }
    });
    
    // Function to create the installation
    let create_installation = move |_| {
        debug!("Creating installation with name: {}", name.read());

        // Validate name length
        let installation_name = name.read().trim().to_string();
        if installation_name.is_empty() {
            installation_error.set(Some("Installation name cannot be empty.".to_string()));
            return;
        }
        
        if installation_name.len() > MAX_NAME_LENGTH {
            installation_error.set(Some(format!("Installation name cannot exceed {} characters.", MAX_NAME_LENGTH)));
            return;
        }
        
        let mut selected_location = location.read().clone();
        if selected_location.is_empty() {
            installation_error.set(Some("Choose where to install first.".to_string()));
            return;
        }

        // Remember the choice as the default for the next installation
        let config = crate::Config { launcher: selected_location.clone() };
        if let Err(e) = std::fs::write(&config_path, serde_json::to_vec(&config).unwrap()) {
            warn!("Failed to save install location choice: {}", e);
        }

        // Custom folder installs get their own subfolder, so deleting the
        // installation can remove exactly what the installer created
        let mut custom_folder = None;
        if let Some(parent) = selected_location.strip_prefix("folder-") {
            let folder = install_subfolder(parent, &installation_name);
            if let Err(e) = std::fs::create_dir_all(&folder) {
                installation_error.set(Some(format!("Could not create {}: {}", folder.display(), e)));
                return;
            }
            selected_location = format!("folder-{}", folder.display());
            custom_folder = Some(folder);
        }

        // Get the universal manifest for Minecraft version and loader information
        if let Some(unwrapped_manifest) = universal_manifest.read().as_ref().and_then(|opt| opt.as_ref()) {
            let minecraft_version = unwrapped_manifest.minecraft_version.clone();
            let loader_type = unwrapped_manifest.loader.r#type.clone();
            let loader_version = unwrapped_manifest.loader.version.clone();

            // Create a basic custom installation with proper defaults
            let mut installation = Installation::new_custom(
                installation_name.clone(),
                minecraft_version,
                loader_type,
                loader_version,
                selected_location,
                unwrapped_manifest.modpack_version.clone(),
            );
            if let Some(folder) = &custom_folder {
                if let Err(e) = std::fs::write(folder.join(crate::FOLDER_MARKER), &installation.id) {
                    installation_error.set(Some(format!("Could not write to {}: {}", folder.display(), e)));
                    return;
                }
            }

            // CRITICAL FIX: Initialize with default-enabled features from universal manifest
            let unwrapped_manifest_clone = unwrapped_manifest.clone();
            
            spawn(async move {
                // Build list of default features
                let mut default_features = vec!["default".to_string()];
                
                // Add all default-enabled components
                for component in &unwrapped_manifest_clone.mods {
                    if component.default_enabled && component.id != "default" && !default_features.contains(&component.id) {
                        default_features.push(component.id.clone());
                        debug!("Added default mod to new installation: {}", component.id);
                    }
                }
                
                for component in &unwrapped_manifest_clone.shaderpacks {
                    if component.default_enabled && component.id != "default" && !default_features.contains(&component.id) {
                        default_features.push(component.id.clone());
                        debug!("Added default shaderpack to new installation: {}", component.id);
                    }
                }
                
                for component in &unwrapped_manifest_clone.resourcepacks {
                    if component.default_enabled && component.id != "default" && !default_features.contains(&component.id) {
                        default_features.push(component.id.clone());
                        debug!("Added default resourcepack to new installation: {}", component.id);
                    }
                }
                
                for include in &unwrapped_manifest_clone.include {
                    if include.default_enabled && !include.id.is_empty() && include.id != "default" 
                       && !default_features.contains(&include.id) {
                        default_features.push(include.id.clone());
                        debug!("Added default include to new installation: {}", include.id);
                    }
                }
                
                for remote in &unwrapped_manifest_clone.remote_include {
                    if remote.default_enabled && remote.id != "default" 
                       && !default_features.contains(&remote.id) {
                        default_features.push(remote.id.clone());
                        debug!("Added default remote include to new installation: {}", remote.id);
                    }
                }
                
                // Initialize the installation with default features
                installation.enabled_features = default_features.clone();
                installation.pending_features = default_features.clone();
                installation.pre_install_features = default_features.clone();
                installation.is_custom_configuration = true;
                installation.selected_preset_id = None;
                
                debug!("Created custom installation with {} default features: {:?}", 
                       installation.enabled_features.len(), installation.enabled_features);
                
                // Mark as fresh installation
                installation.mark_as_fresh();
                
                // Register the installation
                if let Err(e) = crate::installation::register_installation(&installation) {
                    error!("Failed to register installation: {}", e);
                    installation_error.set(Some(format!("Failed to register installation: {}", e)));
                    return;
                }
                
                // Save the installation
                if let Err(e) = installation.save() {
                    error!("Failed to save installation: {}", e);
                    installation_error.set(Some(format!("Failed to save installation: {}", e)));
                    return;
                }
                
                debug!("Successfully created installation: {}", installation.id);
                
                // Call the oncreate handler to finalize
                props.oncreate.call(installation);
            });
        } else {
            error!("Universal manifest not available");
            installation_error.set(Some("Failed to load modpack information. Please try again.".to_string()));
        }
    };
    
    rsx! {
        div { class: "wizard-overlay",
            div { class: "installation-wizard",
                // Header with close button in corner
                div { class: "wizard-header",
                    h2 { "Create New Installation" }
                    button { 
                        class: "close-button",
                        onclick: move |_| props.onclose.call(()),
                        "×"
                    }
                }
                
                // Main content
                div { class: "wizard-content",
                    // Error notification if any
                    if let Some(error) = &*installation_error.read() {
                        div { class: "error-notification",
                            div { class: "error-message", "{error}" }
                            button {
                                class: "error-close",
                                onclick: move |_| installation_error.set(None),
                                "×"
                            }
                        }
                    }
                    
                    // Name section
                    div { class: "wizard-section",
                        h3 { "Installation Name" }
                        div { class: "form-group",
                            label { r#for: "installation-name", "Name your installation:" }
                            input {
                                id: "installation-name",
                                r#type: "text",
                                value: "{name}",
                                maxlength: "{MAX_NAME_LENGTH}",
                                oninput: move |evt| {
                                    let new_value = evt.value().clone();
                                    if new_value.len() <= MAX_NAME_LENGTH {
                                        name.set(new_value);
                                    }
                                },
                                placeholder: "e.g. My Installation"
                            }
                            
                            // Character counter
                            div { class: "character-counter",
                                style: if name.read().len() > MAX_NAME_LENGTH - 5 { 
                                    "color: #ff9d93;" 
                                } else { 
                                    "color: rgba(255, 255, 255, 0.6);" 
                                },
                                "{name.read().len()}/{MAX_NAME_LENGTH}"
                            }
                        }
                        
                        // Suggested names
                        div { class: "suggested-names",
                            span { class: "suggestion-label", "Quick suggestions:" }
                            div { class: "suggestion-chips",
                                for suggestion in suggested_names {
                                    button {
                                        class: "suggestion-chip",
                                        r#type: "button",
                                        onclick: move |_| name.set(suggestion.clone()),
                                        "{suggestion}"
                                    }
                                }
                            }
                        }
                    }
                    
                    // Install location section
                    div { class: "wizard-section",
                        h3 { "Install Location" }
                        div { class: "location-options",
                            button {
                                class: if location_kind == "vanilla" { "location-option selected" } else { "location-option" },
                                r#type: "button",
                                disabled: !vanilla_found,
                                onclick: move |_| location.set("vanilla".to_string()),
                                span { class: "location-option-title", "Vanilla Launcher" }
                                span { class: "location-option-desc",
                                    if vanilla_found { "Adds a profile to the Minecraft Launcher" } else { "Minecraft Launcher not found" }
                                }
                            }
                            button {
                                class: if location_kind == "launcher" { "location-option selected" } else { "location-option" },
                                r#type: "button",
                                onclick: {
                                    let first = launchers_found.first().map(|(value, _)| value.clone());
                                    move |_| {
                                        if location_kind != "launcher" {
                                            match &first {
                                                Some(value) => location.set(value.clone()),
                                                None => {
                                                    if let Some(value) = pick_launcher_folder(&mut installation_error) {
                                                        location.set(value);
                                                    }
                                                }
                                            }
                                        }
                                    }
                                },
                                span { class: "location-option-title", "Prism Launcher / MultiMC" }
                                span { class: "location-option-desc", "Creates an instance in the launcher" }
                            }
                            button {
                                class: if location_kind == "folder" { "location-option selected" } else { "location-option" },
                                r#type: "button",
                                onclick: move |_| {
                                    if location_kind != "folder" {
                                        if let Some(value) = pick_install_folder() {
                                            location.set(value);
                                        }
                                    }
                                },
                                span { class: "location-option-title", "Custom Folder" }
                                span { class: "location-option-desc", "Only installs the files into a folder you choose" }
                            }
                        }

                        if location_kind == "launcher" {
                            div { class: "location-details",
                                select {
                                    class: "location-select",
                                    value: "{location}",
                                    onchange: move |evt| location.set(evt.value()),
                                    for (value, label) in launchers_found.clone() {
                                        option { value: "{value}", selected: *location.read() == value, "{label}" }
                                    }
                                    if location.read().starts_with("custom-") {
                                        option {
                                            value: "{location}",
                                            selected: true,
                                            "{location_path}"
                                        }
                                    }
                                }
                                button {
                                    class: "location-browse-button",
                                    r#type: "button",
                                    onclick: move |_| {
                                        if let Some(value) = pick_launcher_folder(&mut installation_error) {
                                            location.set(value);
                                        }
                                    },
                                    "Other launcher folder..."
                                }
                            }
                        }

                        if location_kind == "folder" {
                            div { class: "location-details",
                                span { class: "location-path", "Installs into: {install_folder_preview}" }
                                button {
                                    class: "location-browse-button",
                                    r#type: "button",
                                    onclick: move |_| {
                                        if let Some(value) = pick_install_folder() {
                                            location.set(value);
                                        }
                                    },
                                    "Change folder..."
                                }
                            }
                            div { class: "location-warning",
                                if let Some(m) = universal_manifest.read().as_ref().and_then(|opt| opt.as_ref()) {
                                    p {
                                        "No launcher profile will be created. You need to set up Minecraft {m.minecraft_version} with {m.loader.r#type} loader {m.loader.version} yourself and point it at this folder."
                                    }
                                }
                                p { "Deleting the installation deletes this folder too." }
                            }
                        }
                    }

                    // Minecraft info section - just to show what they're creating
                    if let Some(unwrapped_manifest) = universal_manifest.read().as_ref().and_then(|opt| opt.as_ref()) {
                        div { class: "wizard-section minecraft-info",
                            div { class: "info-row",
                                div { class: "info-item",
                                    span { class: "info-label", "Minecraft:" }
                                    span { class: "info-value", "{unwrapped_manifest.minecraft_version}" }
                                }
                                
                                div { class: "info-item",
                                    span { class: "info-label", "Loader:" }
                                    span { class: "info-value", "{unwrapped_manifest.loader.r#type} {unwrapped_manifest.loader.version}" }
                                }
                            }
                            
                            // Show what will be included by default
                            div { class: "default-features-info",
                                p { class: "info-description", 
                                    "You can customize further in the next step."
                                }
                            }
                        }
                    } else {
                        div { class: "loading-section",
                            div { class: "loading-spinner" }
                            div { class: "loading-text", "Loading modpack information..." }
                        }
                    }
                }
                
                // Footer with buttons
                div { class: "wizard-footer",
                    button {
                        class: "cancel-button",
                        onclick: move |_| props.onclose.call(()),
                        "Cancel"
                    }
                    
                    button {
                        class: "create-button",
                        disabled: universal_manifest.read().is_none() || location_kind.is_empty(),
                        onclick: create_installation,
                        "Create Installation"
                    }
                }
            }
            
            // Add manifest error display
            if let Some(error) = manifest_error() {
                ManifestErrorDisplay {
                    error: error.message.clone(),
                    error_type: format!("{}", error.error_type),
                    file_name: error.file_name.clone(),
                    onclose: move |_| manifest_error.set(None),
                    onreport: move |_| {
                        let _ = open_url("https://discord.com/channels/778965021656743966/1234506784626970684");
                    }
                }
            }
        }
    }
}

// Installation management page
#[component]
pub fn InstallationManagementPage(
    installation_id: String,
    onback: EventHandler<()>,
    installations: Signal<Vec<Installation>>,
) -> Element {
    // Get icon base64 for header
    let icon_base64 = {
        use base64::{Engine, engine::general_purpose::STANDARD};
        Some(STANDARD.encode(include_bytes!("assets/icon.png")))
    };
    
    // State for the current tab
    let mut active_tab = use_signal(|| "features");

    // Clone installation_id BEFORE moving it into use_memo
    let installation_id_for_memo = installation_id.clone();

    // Load the installation data
    let installation_result = use_memo(move || {
        crate::installation::load_installation(&installation_id_for_memo)
    });

    // Installation status signals
    let mut is_installing = use_signal(|| false);
    let mut installation_error = use_signal(|| Option::<String>::None);
    
    // Progress tracking signals
    let installation_progress = use_signal(|| 0i64);
    let installation_total = use_signal(|| 0i64);
    let installation_status = use_signal(|| String::new());
    
    // Handle installation not found
    if let Err(e) = &*installation_result.read() {
        return rsx! {
            div { class: "error-container",
                h2 { "Installation Not Found" }
                p { "The requested installation could not be found." }
                p { "Error: {e}" }
                
                button {
                    class: "back-button",
                    onclick: move |_| onback.call(()),
                    "Back to Home"
                }
            }
        };
    }
    
    // Unwrap installation from result
    let installation = installation_result.read().as_ref().unwrap().clone();
    // Custom folder installs have no launcher profile, so memory/JVM settings don't apply
    let is_custom_folder = installation.launcher_type.starts_with("folder-");
    
    // Create the installation state signal
    let installation_state = use_signal(|| installation.clone());
    
    // Clone needed values
    let installation_id_for_delete = installation.id.clone();
    let installation_for_update = installation.clone();
    
    // State for modification tracking
    let mut has_changes = use_signal(|| false);
    let enabled_features = use_signal(|| installation.enabled_features.clone());
    let memory_allocation = use_signal(|| installation.memory_allocation);
    let java_args = use_signal(|| installation.java_args.clone());
    let selected_preset = use_signal(|| Option::<String>::None);
    
    // State for tracking modifications in different areas 
    let features_modified = use_signal(|| false);
    let performance_modified = use_signal(|| false);
    
    // Filter text for feature search
    let filter_text = use_signal(|| String::new());

    // Add this with other state declarations
    let mut show_update_warning = use_signal(|| false);
    
    // Preset update message signal

    // Effect to detect changes
    use_effect({
        let enabled_features_for_effect = enabled_features.clone();
        let original_features = installation.enabled_features.clone();
        let mut features_modified_copy = features_modified.clone();
        
        move || {
            let features_changed = enabled_features_for_effect.read().clone() != original_features;
            
            // Update specific modification flags
            features_modified_copy.set(features_changed);
            
            // Only set has_changes for feature changes, not memory changes
            has_changes.set(features_changed);
        }
    });
    
    // Handle install/update with progress tracking
    let installation_for_update_clone = installation_for_update.clone();

    // Define the actual update process
// Updated proceed_with_update function with proper progress tracking


let mut proceed_with_update = {
    let installation_for_update_clone = installation_for_update_clone.clone();
    let enabled_features = enabled_features.clone();
    let memory_allocation = memory_allocation.clone();
    let java_args = java_args.clone();
    let mut is_installing = is_installing.clone();
    let installation_error = installation_error.clone();
    let mut installation_progress = installation_progress.clone();
    let installation_total = installation_total.clone();
    let mut installation_status = installation_status.clone();
    let has_changes = has_changes.clone();
    let features_modified = features_modified.clone();
    let performance_modified = performance_modified.clone();
    let installations = installations.clone();
    let installation_state = installation_state.clone();
    let selected_preset = selected_preset.clone();
    let installation_id_for_clear = installation_id.clone(); // Add this for session clearing
    
    move || {
        is_installing.set(true);
        
        // Reset progress before starting
        installation_progress.set(0);
        installation_status.set("Preparing installation...".to_string());
        
        let mut installation_clone = installation_for_update_clone.clone();


        // Save the user's current selections as pending
        let current_features = enabled_features.read().clone();
        let current_preset = selected_preset.read().clone();
        
        debug!("Saving pre-install selections - preset: {:?}, features: {:?}", current_preset, current_features);
        installation_clone.save_pre_install_selections(current_preset, current_features.clone());
        
        // Update settings
        installation_clone.enabled_features = current_features;
        installation_clone.memory_allocation = *memory_allocation.read();
        installation_clone.java_args = java_args.read().clone();
        installation_clone.modified = true;
        
        let http_client = crate::CachedHttpClient::new();
        let mut installation_error_clone = installation_error.clone();
        let mut progress = installation_progress.clone();
        let mut total = installation_total.clone();
        let mut status = installation_status.clone();
        let mut is_installing_clone = is_installing.clone();
        let mut has_changes_clone = has_changes.clone();
        let mut features_modified_clone = features_modified.clone();
        let mut performance_modified_clone = performance_modified.clone();
        let mut installations = installations.clone();
        let mut installation_state = installation_state.clone();
        let installation_id = installation_clone.id.clone();
        let installation_id_for_clear_async = installation_id_for_clear.clone(); // Clone for async

        spawn(async move {
            // Calculate total items for accurate progress tracking
            match crate::universal::load_universal_manifest(&http_client, None).await {
                Ok(manifest) => {
                    let enabled_features = installation_clone.enabled_features.clone();
                    
                    // Count all components that will be processed
                    let mut total_items = 0;
                    
                    // Count mods (including default ones)
                    total_items += manifest.mods.iter()
                        .filter(|m| {
                            if m.id == "default" || !m.optional {
                                true
                            } else {
                                enabled_features.contains(&m.id)
                            }
                        })
                        .count();
                    
                    // Count shaderpacks
                    total_items += manifest.shaderpacks.iter()
                        .filter(|s| {
                            if s.id == "default" || !s.optional {
                                true
                            } else {
                                enabled_features.contains(&s.id)
                            }
                        })
                        .count();
                    
                    // Count resourcepacks
                    total_items += manifest.resourcepacks.iter()
                        .filter(|r| {
                            if r.id == "default" || !r.optional {
                                true
                            } else {
                                enabled_features.contains(&r.id)
                            }
                        })
                        .count();
                    
                    // Count includes
                    total_items += manifest.include.iter()
                        .filter(|i| {
                            if i.id.is_empty() || i.id == "default" || !i.optional {
                                true
                            } else {
                                enabled_features.contains(&i.id)
                            }
                        })
                        .count();
                    
                    // Count remote includes
                    total_items += manifest.remote_include.iter()
                        .filter(|r| {
                            if r.id == "default" || !r.optional {
                                true
                            } else {
                                enabled_features.contains(&r.id)
                            }
                        })
                        .count();
                    
                    // Add overhead tasks (BUT DON'T INCLUDE THEM IN PROGRESS UNTIL THEY'RE DONE)
                    let overhead_tasks = 4;
                    total.set(total_items as i64); // Don't add overhead to total yet
                    progress.set(0);
                    status.set("Starting installation...".to_string());
                    
                    debug!("Total installation items: {}", total_items);
                    
                    // Create progress callback that properly tracks component downloads
                    let mut completed_items = 0i64;
                    let progress_callback = move || {
                        completed_items += 1;
                        progress.set(completed_items);
                        let current = completed_items;
                        let total_val = *total.read();
                        
                        let percent = if total_val > 0 {
                            ((current as f64 / total_val as f64) * 100.0) as i64
                        } else {
                            0
                        };
                        
                        // Update status based on progress
                        if percent < 30 {
                            status.set(format!("Downloading components... {}/{}", current, total_val));
                        } else if percent < 60 {
                            status.set(format!("Installing mods... {}/{}", current, total_val));
                        } else if percent < 90 {
                            status.set(format!("Configuring installation... {}/{}", current, total_val));
                        } else {
                            status.set(format!("Nearly finished... {}/{}", current, total_val));
                        }
                        
                        debug!("Progress update: {}/{} ({}%)", current, total_val, percent);
                    };
                    
                    // Run the installation
                    match installation_clone.install_or_update_with_progress(&http_client, progress_callback).await {
                        Ok(failures) => {
                            if !failures.is_empty() {
                                let summary: String = failures
                                    .iter()
                                    .map(|f| format!("[{}] {}: {}", f.kind, f.name, f.error))
                                    .collect::<Vec<_>>()
                                    .join("; ");
                                warn!(
                                    "Installation completed with {} skipped item(s): {}",
                                    failures.len(),
                                    summary
                                );
                                installation_error_clone.set(Some(format!(
                                    "Installed successfully, but {} file(s) could not be downloaded and were skipped \
                                    (see error.log in the installation folder for details).",
                                    failures.len()
                                )));
                            }
                            // NOW handle overhead tasks with proper progress updates
                            status.set("Finalizing installation...".to_string());
                            
                            // Update total to include overhead
                            let new_total = total_items as i64 + overhead_tasks;
                            total.set(new_total);
                            
                            // Complete overhead tasks one by one
                            for i in 1..=overhead_tasks {
                                progress.set(total_items as i64 + i);
                                match i {
                                    1 => status.set("Saving configuration...".to_string()),
                                    2 => status.set("Creating launcher profile...".to_string()),
                                    3 => status.set("Setting up game files...".to_string()),
                                    4 => status.set("Completing installation...".to_string()),
                                    _ => {}
                                }
                                
                                // Small delay to show each step
                                tokio::time::sleep(tokio::time::Duration::from_millis(200)).await;
                            }
                            
                            // FINAL: Set to 100% and mark as complete
                            progress.set(new_total);
                            status.set("Installation completed successfully!".to_string());
                            
                            debug!("Installation completed successfully, progress: {}/{}", new_total, new_total);
                            
                            // IMPORTANT: Clear session state after successful installation
                            crate::launcher::features_tab::clear_session_state(&installation_id_for_clear_async);
                            debug!("Cleared session state for installation {}", installation_id_for_clear_async);
                            
                            // Commit the installation after success
                            installation_clone.commit_installation();
                            
                            // Update installation state
                            installation_clone.installed = true;
                            installation_clone.update_available = false;
                            installation_clone.preset_update_available = false;
                            installation_clone.modified = false;
                            
                            // Update the universal version
                            if let Ok(manifest) = crate::universal::load_universal_manifest(&http_client, None).await {
                                installation_clone.universal_version = manifest.modpack_version;
                            }
                            
                            // Update preset version if needed
                            if let Some(base_preset_id) = &installation_clone.base_preset_id {
                                if let Ok(presets) = crate::preset::load_presets(&http_client, None).await {
                                    if let Some(preset) = presets.iter().find(|p| p.id == *base_preset_id) {
                                        installation_clone.base_preset_version = preset.preset_version.clone();
                                    }
                                }
                            }
                            
                            // Save the installation
                            if let Err(e) = installation_clone.save() {
                                error!("Failed to save installation: {}", e);
                                installation_error_clone.set(Some(format!("Failed to save installation: {}", e)));
                            } else {
                                debug!("Successfully saved installation state");
                                
                                // Update UI state only after successful save
                                installation_state.set(installation_clone.clone());
                                
                                // Update the installations list
                                installations.with_mut(|list| {
                                    if let Some(index) = list.iter().position(|i| i.id == installation_id) {
                                        list[index] = installation_clone;
                                    }
                                });
                                
                                // Clear modification flags
                                has_changes_clone.set(false);
                                features_modified_clone.set(false);
                                performance_modified_clone.set(false);
                                
                                debug!("Installation UI state updated successfully");
                            }
                            
                            // Wait a moment to show completion, then close
                            tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
                            debug!("Closing progress window after successful installation");
                            is_installing_clone.set(false);
                        },
                        Err(e) => {
                            error!("Installation failed: {}", e);
                            installation_error_clone.set(Some(format!("Installation failed: {}", e)));
                            status.set("Installation failed!".to_string());
                            // Don't auto-close on failure
                            // Don't clear session state on failure - let user retry with same selections
                        }
                    }
                },
                Err(e) => {
                    error!("Failed to load manifest: {}", e);
                    installation_error_clone.set(Some(format!("Failed to load manifest: {}", e)));
                    status.set("Failed to load manifest!".to_string());
                    is_installing_clone.set(false);
                }
            }
        });
    }
};


    // Handle update function
    let handle_update = {
        let mut proceed_with_update = proceed_with_update.clone();
        let installation_state = installation_state.clone();
        let mut show_update_warning = show_update_warning.clone();
        
        move |_| {
            // Check if this is an update (not first install)
            if installation_state.read().installed {
                // Show the update warning dialog
                show_update_warning.set(true);
            } else {
                // First install - proceed directly
                proceed_with_update();
            }
        }
    };
        
    // Button label and state
let (action_button_label, button_class, button_disabled) = {
    let current_installation = installation_state.read();
    let installed = current_installation.installed;
    let update_available = current_installation.update_available;
    let preset_update_available = current_installation.preset_update_available;
    let has_changes = *has_changes.read();
    let is_installing = *is_installing.read();
    
    if is_installing {
        ("INSTALLING...", "footer-action-button installing", true)
    } else if !installed {
        // Not installed - always allow installation
        ("INSTALL", "footer-action-button install", false)
    } else if update_available || preset_update_available {
        // Update available - show update button
        ("UPDATE", "footer-action-button update", false)
    } else if has_changes {
        // User made changes - allow modification
        ("MODIFY", "footer-action-button modify", false)
    } else {
        // Installed and up-to-date with no changes
        ("INSTALLED", "footer-action-button up-to-date", true)
    }
};  
    // Load universal manifest for features
    let universal_manifest = use_resource(move || async {
        match crate::universal::load_universal_manifest(&crate::CachedHttpClient::new(), None).await {
            Ok(manifest) => {
                debug!("Successfully loaded universal manifest for features");
                Some(manifest)
            },
            Err(e) => {
                error!("Failed to load universal manifest: {}", e);
                None
            }
        }
    });
    
    // Load presets
    let presets = use_resource(move || async {
        match crate::preset::load_presets(&crate::CachedHttpClient::new(), None).await {
            Ok(presets) => {
                debug!("Successfully loaded {} presets", presets.len());
                presets
            },
            Err(e) => {
                error!("Failed to load presets: {}", e);
                Vec::new()
            }
        }
    });

rsx! {
    div { 
        class: "installation-management-container installation-page",
            // Show progress view if installing
                if *is_installing.read() {
                    div { class: "installation-page",
                        ProgressView {
                            value: *installation_progress.read(),
                            max: *installation_total.read(),
                            status: installation_status.read().clone(),
                            title: format!("Installing {}", installation.name),
                            on_complete: Some(EventHandler::new(move |_| {
                                debug!("Progress view signaled completion");
                                is_installing.set(false);
                            }))
                        }
                    }
                } else {
                // Modern unified header
                header { class: "modern-header",
                    div { class: "header-left",
                        if let Some(icon_base64) = icon_base64 {
                            img { 
                                class: "header-logo",
                                src: "data:image/png;base64,{icon_base64}",
                                alt: "Logo"
                            }
                        }

                        button {
                            class: "nav-tab back-tab",
                            onclick: move |_| onback.call(()),
                            "← Back"
                        }
                    }

                    div { class: "header-center",
                        button {
                            class: if *active_tab.read() == "features" {
                                "nav-tab tab-features active" 
                            } else { 
                                "nav-tab tab-features" 
                            },
                            onclick: move |_| active_tab.set("features"),
                            "Features"
                            
                            if *features_modified.read() {
                                span { class: "tab-modified-dot" }
                            }
                        }
                        
                        button { 
                            class: if *active_tab.read() == "performance" { 
                                "nav-tab tab-performance active" 
                            } else { 
                                "nav-tab tab-performance" 
                            },
                            disabled: is_custom_folder,
                            title: if is_custom_folder { "Custom folder installs: set memory in your own launcher" } else { "" },
                            onclick: move |_| active_tab.set("performance"),
                            "Performance"
                            
                            if *performance_modified.read() {
                                span { class: "tab-modified-dot" }
                            }
                        }

                        button {
                            class: if *active_tab.read() == "browse" { "nav-tab tab-browse active" } else { "nav-tab tab-browse" },
                            onclick: move |_| active_tab.set("browse"),
                            "Browse"
                        }
                        
                        button { 
                            class: if *active_tab.read() == "settings" { 
                                "nav-tab tab-settings active" 
                            } else { 
                                "nav-tab tab-settings" 
                            },
                            onclick: move |_| active_tab.set("settings"),
                            "Settings"
                        }
                    }

                    div { class: "header-right",
                        h1 { class: "header-title", "{installation.name}" }
                    }
                }

                // Main content area with padding for fixed header/footer
                div { class: "installation-page-content",
                    // Error display
                    if let Some(error) = &*installation_error.read() {
                        div { class: "error-notification",
                            div { class: "error-message", "{error}" }
                            button { 
                                class: "error-close",
                                onclick: move |_| installation_error.set(None),
                                "×"
                            }
                        }
                    }

                    // Update warning dialog (if needed)
                    if *show_update_warning.read() {
                        UpdateWarningDialog {
                            onclose: move |_| show_update_warning.set(false),
                            onproceed: move |_| {
                                show_update_warning.set(false);
                                proceed_with_update();
                            },
                            installation_path: installation.installation_path.clone(), // Add this line
                        }
                    }
                    
                    // Tab content
match *active_tab.read() {
    "features" => {
        rsx! {
            FeaturesTab {
                universal_manifest: universal_manifest.read().clone().flatten(),
                presets: presets.read().clone().unwrap_or_default(),
                enabled_features: enabled_features,
                selected_preset: selected_preset,
                filter_text: filter_text,
                installation_id: installation.id.clone(),
            }
        }
    },
    "performance" => {
        rsx! {
            PerformanceTab {
                memory_allocation: memory_allocation,
                java_args: java_args,
                installation_id: installation.id.clone()
            }
        }
    },
"browse" => {
    rsx! {
        crate::launcher::BrowseTab {
            installation: installation.clone(),
            universal_manifest: universal_manifest.read().clone().flatten(),
        }
    }
},
"settings" => {
    rsx! {
        // Use the regular SettingsTab instead of EnhancedSettingsTab
        crate::launcher::SettingsTab {
            installation: installation.clone(),
            installation_id: installation_id_for_delete.clone(),
            ondelete: move |_| {
                let id_to_delete = installation_id_for_delete.clone();
                installations.with_mut(|list| {
                    list.retain(|inst| inst.id != id_to_delete);
                });
                onback.call(());
            },
            onupdate: move |updated_installation: Installation| {
                installations.with_mut(|list| {
                    if let Some(index) = list.iter().position(|i| i.id == updated_installation.id) {
                        list[index] = updated_installation.clone();
                    }
                });
            }
        }
    }
},
    _ => rsx! { div { "Unknown tab selected" } }
}
                }
                
                // Modern fixed footer
                footer { class: "modern-footer",
                    div { class: "footer-info",
                        div { class: "footer-info-item",
                            span { class: "footer-info-label", "MINECRAFT" }
                            span { class: "footer-info-value", "{installation.minecraft_version}" }
                        }
                        
                        div { class: "footer-divider" }
                        
                        div { class: "footer-info-item",
                            span { class: "footer-info-label", "FEATURES" }
                            span { class: "footer-info-value", 
                                {
                                    let enabled_count = enabled_features.read().len();
                                    if let Some(Some(manifest)) = universal_manifest.read().as_ref() {
                                        // Count actual components, not just feature IDs
                                        let mut actual_count = 0;
                                        
                                        // Count enabled mods
                                        actual_count += manifest.mods.iter()
                                            .filter(|m| enabled_features.read().contains(&m.id) || (!m.optional && m.id == "default"))
                                            .count();
                                        
                                        // Count enabled shaderpacks
                                        actual_count += manifest.shaderpacks.iter()
                                            .filter(|s| enabled_features.read().contains(&s.id) || (!s.optional && s.id == "default"))
                                            .count();
                                        
                                        // Count enabled resourcepacks
                                        actual_count += manifest.resourcepacks.iter()
                                            .filter(|r| enabled_features.read().contains(&r.id) || (!r.optional && r.id == "default"))
                                            .count();
                                        
                                        // Count enabled includes
                                        actual_count += manifest.include.iter()
                                            .filter(|i| {
                                                if i.id.is_empty() || i.id == "default" || !i.optional {
                                                    true
                                                } else {
                                                    enabled_features.read().contains(&i.id)
                                                }
                                            })
                                            .count();
                                        
                                        let total_components = manifest.mods.len() + 
                                                             manifest.shaderpacks.len() + 
                                                             manifest.resourcepacks.len() + 
                                                             manifest.include.len();
                                        
                                        format!("{}/{}", actual_count, total_components)
                                    } else {
                                        format!("{} enabled", enabled_count)
                                    }
                                }
                            }
                        }
                                                
                        if installation.update_available {
                            Fragment {
                                div { class: "footer-divider" }
                                div { class: "footer-info-item",
                                    span { class: "footer-info-label", "STATUS" }
                                    span { class: "footer-info-value", style: "color: #ffb900;", "Update Available" }
                                }
                            }
                        }
                    }
                    
                    // Action buttons container
                    div { class: "footer-actions",
                        button {
                            class: button_class,
                            disabled: button_disabled,
                            onclick: handle_update,
                            {action_button_label}
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn UpdateWarningDialog(
    onclose: EventHandler<()>,
    onproceed: EventHandler<()>,
    installation_path: PathBuf, // Add this parameter
) -> Element {
    // Function to open the installation folder
    let open_folder = move |_| {
        let path = installation_path.clone();
        
        let result = open::that(&path);
        
        if let Err(e) = result {
            error!("Failed to open installation folder: {}", e);
        }
    };
    
    rsx! {
        div { class: "modal-overlay",
            div { class: "modal-container update-warning-dialog",
                div { class: "modal-header",
                    h3 { "UPDATE WARNING" }
                    button { 
                        class: "modal-close",
                        onclick: move |_| onclose.call(()),
                        "×"
                    }
                }
                
                div { class: "modal-content",
                    div { class: "warning-message",
                        p { 
                            "Updating may reset some settings, especially Wynntils settings."
                        }
                        
                        p { 
                            "To protect your Wynntils configuration:"
                        }
                        
                        ol { class: "protection-steps",
                            li { "Click 'Open Folder' below" }
                            li { "Make a backup copy of the 'wynntils' folder" }
                            li { "After updating, restore your backed-up folder if needed" }
                        }
                        
                        div { class: "warning-note",
                            p { 
                                "💡 Tip: Keep your Wynntils folder backed up regularly to avoid losing your custom settings."
                            }
                        }
                    }
                }
                
                div { class: "modal-footer",
                    button { 
                        class: "cancel-button",
                        onclick: move |_| onclose.call(()),
                        "CANCEL"
                    }
                    
                    button { 
                        class: "secondary-button open-folder-button",
                        onclick: open_folder,
                        "OPEN FOLDER"
                    }
                    
                    button { 
                        class: "update-proceed-button",
                        onclick: move |_| onproceed.call(()),
                        "PROCEED"
                    }
                }
            }
        }
    }
}

#[component]
fn ProgressView(
    value: i64,
    max: i64,
    status: String,
    title: String,
    on_complete: Option<EventHandler<()>>, // Add callback for completion
) -> Element {
    // Calculate percentage accurately
    let percentage = if max > 0 { 
        ((value as f64 / max as f64) * 100.0) as i64 
    } else { 
        0 
    };
    
    // FIXED: Proper completion detection - must be exact match and status indicates completion
    let is_complete = value >= max && max > 0 && value > 0 && (
        status.contains("completed") || 
        status.contains("Complete") || 
        status.contains("successfully") ||
        status.contains("Installation completed successfully!") ||
        (percentage >= 100 && status.contains("success"))
    );
    
    debug!("Progress: {}/{}, {}%, complete: {}, status: '{}'", value, max, percentage, is_complete, status);
    
    // Auto-close when actually complete
    if is_complete {
        use_effect({
            let on_complete = on_complete.clone();
            move || {
                debug!("Installation complete, scheduling auto-close");
                spawn(async move {
                    // Brief delay to show completion
                    tokio::time::sleep(tokio::time::Duration::from_millis(800)).await;
                    debug!("Auto-closing progress window");
                    if let Some(callback) = on_complete {
                        callback.call(());
                    }
                });
            }
        });
    }
    
    // Display status with proper completion handling
    let display_status = if is_complete {
        "Installation completed successfully!".to_string()
    } else if status.is_empty() {
        format!("Processing... {}%", percentage)
    } else if percentage >= 99 && !is_complete {
        format!("{} - Finalizing...", status)
    } else {
        status.clone()
    };
    
    // Determine current step based on percentage
    let current_step = if is_complete {
        "complete"
    } else if percentage >= 90 {
        "finish"
    } else if percentage >= 60 {
        "configure"
    } else if percentage >= 30 {
        "extract"
    } else if percentage > 0 {
        "download"
    } else {
        "prepare"
    };
    
    let steps = vec![
        ("prepare", "Prepare"),
        ("download", "Download"),
        ("extract", "Extract"),
        ("configure", "Configure"),
        ("finish", "Finish"),
        ("complete", "Complete"),
    ];
    
    // Find current step index
    let active_step_index = steps.iter().position(|(id, _)| id == &current_step).unwrap_or(0);
    
    // Determine if we should show the download warning
    let show_download_warning = !is_complete && percentage < 90;
    
    rsx! {
        div { 
            class: "progress-container",
            "data-complete": if is_complete { "true" } else { "false" },
            
            div { class: "progress-header",
                h1 { "{title}" }
            }
            
            div { class: "progress-content",
                // Step indicators
                div { class: "progress-steps",
                    for (index, (_, step_label)) in steps.iter().enumerate() {
                        {
                            let step_class = if index < active_step_index {
                                "progress-step completed"
                            } else if index == active_step_index {
                                "progress-step active"
                            } else {
                                "progress-step"
                            };
                            
                            rsx! {
                                div { 
                                    class: "{step_class}",
                                    div { class: "step-dot" }
                                    div { class: "step-label", "{step_label}" }
                                }
                            }
                        }
                    }
                }
                
                // Progress bar with accurate percentage
                div { class: "progress-track",
                    div { 
                        class: "progress-bar", 
                        style: "width: {percentage}%;"
                    }
                }
                
                // Progress details
                div { class: "progress-details",
                    div { class: "progress-percentage", "{percentage}%" }
                }
                
                p { class: "progress-status", "{display_status}" }
                
                // Download warning - NEW ADDITION
                if show_download_warning {
                    div { class: "progress-warning",
                        div { class: "warning-icon", "⏱️" }
                        div { class: "warning-text",
                            p { 
                                class: "warning-main",
                                "Installation may take 5-15 minutes depending on your connection and selected features."
                            }
                            p { 
                                class: "warning-sub",
                                "Please don't close this window - the process is working even if it appears to pause briefly."
                            }
                        }
                    }
                }
                
                // Success indicator when complete
                if is_complete {
                    div { class: "completion-indicator",
                        "✓ Ready to play!"
                    }
                }
                
                // Debug info (remove in production)
                if cfg!(debug_assertions) {
                    p { 
                        class: "progress-debug",
                        style: "color: rgba(255, 255, 255, 0.5); font-size: 0.8rem; margin-top: 10px;",
                        "Debug: {value}/{max} items, percentage: {percentage}%, complete: {is_complete}"
                    }
                }
            }
        }
    }
}

/// New header component with tabs - updated to display tab groups 1-3 in main row
#[component]
fn AppHeader(
    installations: Signal<Vec<Installation>>,
    current_installation_id: Signal<Option<String>>,
    on_select_installation: EventHandler<String>,
    on_go_home: EventHandler<()>,
    show_installation_tabs: bool,
) -> Element {
    let icon_base64 = {
        use base64::{Engine, engine::general_purpose::STANDARD};
        STANDARD.encode(include_bytes!("assets/icon.png"))
    };
    
    // For home page - show simple header with home/installations navigation
    if !show_installation_tabs {
        return rsx! {
            header { class: "modern-header",
                div { class: "header-left",
                    img { 
                        class: "header-logo", 
                        src: "data:image/png;base64,{icon_base64}",
                        alt: "Logo"
                    }
                    h1 { class: "header-title", "MAJESTIC OVERHAUL" }
                }
                
                div { class: "header-center",
                    button { 
                        class: if current_installation_id.read().is_none() { 
                            "nav-tab active" 
                        } else { 
                            "nav-tab" 
                        },
                        onclick: move |_| on_go_home.call(()),
                        "Home"
                    }
                    
                    // Direct installation tabs - CHANGED FROM take(3) TO take(2)
                    for installation in installations().iter().take(2) {
                        {
                            let id = installation.id.clone();
                            let name = installation.name.clone();
                            let is_active = current_installation_id.read().as_ref().map_or(false, |current_id| current_id == &id);
                            
                            rsx! {
                                button {
                                    class: if is_active { "nav-tab active" } else { "nav-tab" },
                                    onclick: move |_| on_select_installation.call(id.clone()),
                                    "{name}"
                                }
                            }
                        }
                    }
                    
                    // More dropdown if needed
                    if installations().len() > 1 {
                        div { class: "dropdown",
                            button { class: "nav-tab", "More ▼" }
                            div { class: "dropdown-content",
                                // CHANGED FROM skip(3) TO skip(2)
                                for installation in installations().iter().skip(2) {
                                    {
                                        let id = installation.id.clone();
                                        let name = installation.name.clone();
                                        let is_active = current_installation_id.read().as_ref().map_or(false, |current_id| current_id == &id);
                                        
                                        rsx! {
                                            button {
                                                class: if is_active { "dropdown-item active" } else { "dropdown-item" },
                                                onclick: move |_| on_select_installation.call(id.clone()),
                                                "{name}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    
                    // New installation button
                    button { 
                        class: "nav-tab",
                        onclick: move |_| on_select_installation.call("new".to_string()),
                        "+"
                    }
                }

            }
        };
    }
    
    // If we need installation management tabs (this path might not be used anymore)
    rsx! { Fragment {} }
}

#[derive(Debug, Clone)]
pub struct AppProps {
    pub config: super::Config,
    pub config_path: PathBuf,
    pub installations: Vec<Installation>,
}

// Fixed app function
pub fn app() -> Element {
    let props = use_context::<AppProps>();
    let css = include_str!("assets/style.css");
    
    // State management
    let mut error_signal = use_signal(|| Option::<String>::None);
    let mut manifest_error = use_signal(|| Option::<ManifestError>::None);
    
    // Installation handling
    let mut current_installation_id = use_signal(|| Option::<String>::None);
    let mut installations = use_signal(|| props.installations.clone());

    // Load universal manifest with error handling

    let manifest_error_clone = manifest_error.clone();
    let universal_manifest = use_resource(move || {
        let mut manifest_error = manifest_error_clone.clone();
        async move {
            debug!("Loading universal manifest...");
        match crate::universal::load_universal_manifest(&CachedHttpClient::new(), None).await {
            Ok(manifest) => {
                debug!("Successfully loaded universal manifest: {}", manifest.name);
                Some(manifest)
            },
            Err(e) => {
                error!("Failed to load universal manifest: {}", e);
                spawn(async move {
                    manifest_error.set(Some(e.clone()));
                });
                None
            }
        }
    } // <- Make sure this closing brace exists
}); // <- And this closing parenthesis and semicolon
    
    // Load changelog
let changelog = use_resource(move || async {
    match crate::changelog::fetch_changelog(&CachedHttpClient::new()).await {
        Ok(changelog) => {
            debug!("Successfully loaded changelog with {} entries", changelog.entries.len());
            Some(changelog)
        },
        Err(e) => {
            error!("Failed to load changelog: {}", e);
            None
        }
    }
});

let mut changelog_signal = use_signal(|| None::<ChangelogData>);
use_effect(move || {
    if let Some(Some(changelog_data)) = changelog.read().as_ref() {
        debug!("App: Setting changelog_signal with {} entries", changelog_data.entries.len());
        if let Some(ref config) = changelog_data.homepage_config {
            debug!("App: Changelog has homepage_config - button: '{}' -> '{}'", 
                   config.footer_button.text, config.footer_button.link);
        }
        changelog_signal.set(Some(changelog_data.clone()));
    } else {
        debug!("App: No changelog data to set");
    }
});
    
    use_effect(move || {
    let installations = installations.clone();
    let http_client = CachedHttpClient::new();
    
    spawn(async move {
        // Check for updates on startup
        for mut installation in installations.read().clone() {
            if installation.installed {
                if let Ok(presets) = crate::preset::load_presets(&http_client, None).await {
                    let _ = installation.check_for_updates(&http_client, &presets).await;
                }
            }
        }
    });
});

    // Modal context for popups
    let mut modal_context = use_context_provider(ModalContext::default);
    
    // Show error modal if error exists
    if let Some(e) = error_signal() {
        modal_context.open("Error", rsx! {
            p {
                "The installer encountered an error. If the problem persists, please report it in #📂modpack-issues on Discord."
            }
            textarea { class: "error-area", readonly: true, "{e}" }
        }, false, Some(move |_| error_signal.set(None)));
    }

    // Build CSS content
    let css_content = css
        .replace("<BG_COLOR>", "#320625")
        .replace("<BG_IMAGE>", "https://raw.githubusercontent.com/Wynncraft-Overhaul/installer/master/src/assets/background_installer.png")
        .replace("<SECONDARY_FONT>", "\"HEADER_FONT\"")
        .replace("<PRIMARY_FONT>", "\"REGULAR_FONT\"");
    
// Add custom category styles
let category_styles = include_str!("assets/category-styles.css");
let feature_styles = include_str!("assets/expanded-feature-styles.css");
let preset_styles = include_str!("assets/preset-styles.css");
let search_styles = include_str!("assets/search-results-styles.css");
let modal_styles = include_str!("assets/modal-styles.css");
let installation_header_styles = include_str!("assets/installation-header-styles.css");
let browse_styles = include_str!("assets/browse-styles.css");
let pixel_styles = include_str!("assets/pixel-style.css");
//let file_tree_styles = include_str!("assets/file-tree-styles.css");

// Combine all CSS files
let complete_css = format!("{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}", 
    css_content, 
    category_styles, 
    feature_styles, 
    preset_styles, 
    search_styles,
    modal_styles,
    installation_header_styles,
    browse_styles,
    pixel_styles
);

    let mut modal_context = use_context_provider(ModalContext::default);
    
    // Show error modal if error exists
    if let Some(e) = error_signal() {
        modal_context.open("Error", rsx! {
            p {
                "The installer encountered an error. If the problem persists, please report it in #📂modpack-issues on Discord."
            }
            textarea { class: "error-area", readonly: true, "{e}" }
        }, false, Some(move |_| error_signal.set(None)));
    }

    // [Keep existing CSS building code...]

    // NEW: Determine if we should show the header and what type
    let show_header = universal_manifest.read().is_some();
    let is_on_installation_page = current_installation_id.read().is_some() && 
                                 current_installation_id.read().as_ref().map_or(false, |id| id != "new");

    // Create header component based on current page
    let header_component = if show_header {
        Some(rsx! {
            AppHeader {
                installations: installations.clone(),
                current_installation_id: current_installation_id.clone(),
                show_installation_tabs: false, // NEW: Never show installation tabs in main header
                on_select_installation: move |id: String| {
                    if id == "new" {
                        current_installation_id.set(Some(id));
                    } else {
                        current_installation_id.set(Some(id));
                    }
                },
                on_go_home: move |_| {
                    current_installation_id.set(None);
                }
            }
        })
    } else {
        None
    };

    // Determine what content to show
    let main_content = if universal_manifest.read().is_none() {
        // Loading screen while universal manifest loads
        rsx! {
            div { class: "loading-container",
                div { class: "loading-spinner" }
                div { class: "loading-text", "Loading modpack information..." }
                p { class: "loading-info", "This may take a moment. Please wait..." }
            }
        }
    } else {
        // Main content based on current state
        if current_installation_id.read().is_none() {
            // Home page - show installations or welcome screen
            rsx! {
                HomePage {
                    installations,
                    error_signal: error_signal.clone(),
                    changelog: changelog_signal,
                    current_installation_id: current_installation_id.clone(),
                }
            }
        } else if current_installation_id.read().as_ref().map_or(false, |id| id == "new") {
            // New installation flow
            rsx! {
                SimplifiedInstallationWizard {
                    onclose: move |_| {
                        current_installation_id.set(None);
                    },
                    oncreate: move |new_installation: Installation| {
                        installations.with_mut(|list| {
                            list.insert(0, new_installation.clone());
                        });
                        current_installation_id.set(Some(new_installation.id));
                        ()
                    }
                }
            }
        } else {
            // Specific installation management page - NO REGULAR HEADER HERE
            let back_handler = EventHandler::new(move |_| {
                current_installation_id.set(None);
            });
            
            let id = current_installation_id.read().as_ref().unwrap().clone();
            
            rsx! {
                InstallationManagementPage {
                    installation_id: id,
                    onback: back_handler,
                    installations: installations.clone()
                }
            }
        }
    };

    // Combine components for final render
    rsx! {
        div {
            style { {complete_css} }
            Modal {}
            BackgroundParticles {}
            
            // Show header ONLY when NOT on installation page
            if let Some(header) = header_component {
                if !is_on_installation_page {
                    {header}
                }
            }

            div { 
                class: if is_on_installation_page {
                    "main-container installation-page" // Different class for installation pages
                } else {
                    "main-container"
                },
                {main_content}
            }
            
            // Only show footer on home page (not installation pages)
if current_installation_id.read().is_none() && universal_manifest.read().is_some() {
    Footer { changelog: changelog_signal() }  
}
            
            // Add manifest error display outside of the main container
            if let Some(error) = manifest_error() {
                ManifestErrorDisplay {
                    error: error.message.clone(),
                    error_type: format!("{}", error.error_type),
                    file_name: error.file_name.clone(),
                    onclose: move |_| manifest_error.set(None),
                    onreport: move |_| {
                        let _ = open_url("https://discord.com/channels/778965021656743966/1234506784626970684");
                    }
                }
            }
        }
    }
}
