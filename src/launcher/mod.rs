
pub mod config;

// Correct imports
pub use config::{update_jvm_args, get_jvm_args};

// Component modules - features_tab remains public
pub mod features_tab;
mod performance_tab;
mod settings_tab;
pub mod browse_tab;

// Updated exports
pub use features_tab::FeaturesTab;
pub use performance_tab::PerformanceTab;
pub use settings_tab::SettingsTab;
pub use browse_tab::BrowseTab;

