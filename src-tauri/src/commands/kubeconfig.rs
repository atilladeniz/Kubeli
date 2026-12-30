#![allow(unused_variables)]

use crate::k8s::{
    KubeConfig, KubeconfigSource, KubeconfigSourceInfo, KubeconfigSourceType,
    KubeconfigSourcesConfig,
};
use tauri::{command, AppHandle};
use tauri_plugin_fs::FsExt;
use tauri_plugin_store::StoreExt;

const STORE_FILENAME: &str = "kubeconfig-sources.json";
const STORE_KEY: &str = "sources_config";

/// Serializes load-modify-save cycles: two concurrent commands would
/// otherwise both read the same state and the second save wins, silently
/// dropping the first change.
static SOURCES_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn lock_sources() -> std::sync::MutexGuard<'static, ()> {
    SOURCES_WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Load sources config from Tauri store
pub(crate) fn load_sources_config(app: &AppHandle) -> KubeconfigSourcesConfig {
    let store = match app.store(STORE_FILENAME) {
        Ok(s) => s,
        Err(_) => return KubeConfig::default_sources_config(),
    };

    match store.get(STORE_KEY) {
        Some(value) => serde_json::from_value::<KubeconfigSourcesConfig>(value.clone())
            .unwrap_or_else(|_| KubeConfig::default_sources_config()),
        None => KubeConfig::default_sources_config(),
    }
}

/// Allow configured kubeconfig sources in the fs scope so the frontend
/// watcher can observe them. The static capability scope only covers
/// ~/.kube; user-added sources elsewhere are granted here at runtime.
pub(crate) fn allow_sources_in_fs_scope(app: &AppHandle) {
    let scope = app.fs_scope();
    for source in &load_sources_config(app).sources {
        let path = std::path::Path::new(&source.path);
        let result = match source.source_type {
            KubeconfigSourceType::Folder => scope.allow_directory(path, true),
            KubeconfigSourceType::File => {
                // Watcher also observes the parent dir to catch renames
                if let Some(parent) = path.parent() {
                    let _ = scope.allow_directory(parent, false);
                }
                scope.allow_file(path)
            }
        };
        if let Err(e) = result {
            tracing::warn!(
                "Failed to allow kubeconfig source {} in fs scope: {e}",
                source.path
            );
        }
    }
}

/// Save sources config to Tauri store
fn save_sources_config(app: &AppHandle, config: &KubeconfigSourcesConfig) -> Result<(), String> {
    crate::commands::clusters::kubeconfig::invalidate_sources_cache();
    let store = app
        .store(STORE_FILENAME)
        .map_err(|e| format!("Failed to open store: {}", e))?;

    let value =
        serde_json::to_value(config).map_err(|e| format!("Failed to serialize config: {}", e))?;

    store.set(STORE_KEY, value);
    store
        .save()
        .map_err(|e| format!("Failed to save store: {}", e))?;

    Ok(())
}

/// Get the current kubeconfig sources configuration
#[command]
pub async fn get_kubeconfig_sources(app: AppHandle) -> Result<KubeconfigSourcesConfig, String> {
    Ok(load_sources_config(&app))
}

/// Set the kubeconfig sources configuration
#[command]
pub async fn set_kubeconfig_sources(
    app: AppHandle,
    config: KubeconfigSourcesConfig,
) -> Result<(), String> {
    let _guard = lock_sources();
    save_sources_config(&app, &config)?;
    allow_sources_in_fs_scope(&app);
    Ok(())
}

/// Expand leading `~` and strip trailing path separators (preserving roots).
fn normalize_source_path(path: &str) -> String {
    let expanded = KubeConfig::expand_tilde(path.trim());
    let trimmed = expanded.trim_end_matches(['/', '\\']);
    if trimmed.is_empty() || (trimmed.len() == 2 && trimmed.ends_with(':')) {
        expanded
    } else {
        trimmed.to_string()
    }
}

/// Add a kubeconfig source (file or folder)
#[command]
pub async fn add_kubeconfig_source(
    app: AppHandle,
    path: String,
    source_type: KubeconfigSourceType,
) -> Result<KubeconfigSourcesConfig, String> {
    let path = normalize_source_path(&path);
    if path.is_empty() {
        return Err("Path cannot be empty".to_string());
    }

    let _guard = lock_sources();
    let mut config = load_sources_config(&app);

    // Check for duplicates
    if config
        .sources
        .iter()
        .any(|s| normalize_source_path(&s.path) == path)
    {
        return Err(format!("Source already exists: {}", path));
    }

    // Auto-detect type if path is actually a directory
    let resolved_type = if std::path::Path::new(&path).is_dir() {
        KubeconfigSourceType::Folder
    } else {
        source_type
    };

    config.sources.push(KubeconfigSource {
        path,
        source_type: resolved_type,
    });
    save_sources_config(&app, &config)?;
    allow_sources_in_fs_scope(&app);

    Ok(config)
}

/// Remove a kubeconfig source
#[command]
pub async fn remove_kubeconfig_source(
    app: AppHandle,
    path: String,
) -> Result<KubeconfigSourcesConfig, String> {
    let normalized = normalize_source_path(&path);
    if KubeConfig::is_default_source(&normalized) {
        return Err("Cannot remove the default kubeconfig source".to_string());
    }

    let _guard = lock_sources();
    let mut config = load_sources_config(&app);
    config
        .sources
        .retain(|s| s.path != path && normalize_source_path(&s.path) != normalized);
    save_sources_config(&app, &config)?;

    Ok(config)
}

async fn collect_source_infos_with_default(
    sources: &[KubeconfigSource],
    default_path: &std::path::Path,
) -> Vec<KubeconfigSourceInfo> {
    let mut infos = Vec::new();

    for source in sources {
        let expanded = normalize_source_path(&source.path);
        let is_default = std::path::Path::new(&expanded) == default_path;

        // Standard Kubernetes places the default kubeconfig at ~/.kube/config,
        // which may legitimately not exist when the user manages clusters in
        // other files or folders. Omit a missing default source rather than
        // showing a permanent non-removable "Path does not exist" error.
        if is_default && tokio::fs::metadata(&expanded).await.is_err() {
            continue;
        }

        match KubeConfig::validate_path(&expanded).await {
            Ok(mut info) => {
                info.path = source.path.clone();
                info.is_default = is_default;
                infos.push(info);
            }
            Err(e) => infos.push(KubeconfigSourceInfo {
                path: source.path.clone(),
                source_type: source.source_type.clone(),
                file_count: 0,
                context_count: 0,
                valid: false,
                error: Some(e.to_string()),
                is_default,
            }),
        }
    }

    infos
}

/// List kubeconfig sources with metadata (file count, context count, validity)
#[command]
pub async fn list_kubeconfig_sources(app: AppHandle) -> Result<Vec<KubeconfigSourceInfo>, String> {
    let config = load_sources_config(&app);
    Ok(collect_source_infos_with_default(&config.sources, &KubeConfig::default_path()).await)
}

/// Validate a kubeconfig path (file or folder)
#[command]
pub async fn validate_kubeconfig_path(path: String) -> Result<KubeconfigSourceInfo, String> {
    let normalized = normalize_source_path(&path);
    KubeConfig::validate_path(&normalized)
        .await
        .map_err(|e| e.to_string())
}

/// Set merge mode on/off
#[command]
pub async fn set_kubeconfig_merge_mode(
    app: AppHandle,
    enabled: bool,
) -> Result<KubeconfigSourcesConfig, String> {
    let _guard = lock_sources();
    let mut config = load_sources_config(&app);
    config.merge_mode = enabled;
    save_sources_config(&app, &config)?;

    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_source_path_trims_and_preserves_roots() {
        assert_eq!(normalize_source_path("  /tmp/kube/  "), "/tmp/kube");
        assert_eq!(normalize_source_path("/"), "/");
        assert_eq!(normalize_source_path("C:\\"), "C:\\");
        assert_eq!(normalize_source_path("   "), "");
    }

    #[tokio::test]
    async fn test_collect_source_infos_omits_missing_default_source() {
        let dir = tempfile::tempdir().unwrap();
        let missing_default = dir.path().join("config");
        let custom_file = dir.path().join("prod.yaml");
        std::fs::write(
            &custom_file,
            "apiVersion: v1\nkind: Config\ncontexts:\n- name: prod\n  context:\n    cluster: c\n    user: u\n",
        )
        .unwrap();

        let sources = vec![
            KubeconfigSource {
                path: missing_default.display().to_string(),
                source_type: KubeconfigSourceType::File,
            },
            KubeconfigSource {
                path: custom_file.display().to_string(),
                source_type: KubeconfigSourceType::File,
            },
        ];

        let infos = collect_source_infos_with_default(&sources, &missing_default).await;
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].path, custom_file.display().to_string());
        assert!(infos[0].valid);
        assert!(!infos[0].is_default);
    }

    #[tokio::test]
    async fn test_collect_source_infos_keeps_existing_default_and_invalid_custom() {
        let dir = tempfile::tempdir().unwrap();
        let existing_default = dir.path().join("config");
        std::fs::write(&existing_default, "not: valid: yaml: [[[").unwrap();
        let missing_custom = dir.path().join("missing.yaml");

        let sources = vec![
            KubeconfigSource {
                path: existing_default.display().to_string(),
                source_type: KubeconfigSourceType::File,
            },
            KubeconfigSource {
                path: missing_custom.display().to_string(),
                source_type: KubeconfigSourceType::File,
            },
        ];

        let infos = collect_source_infos_with_default(&sources, &existing_default).await;
        assert_eq!(infos.len(), 2);
        // Existing default with invalid YAML must still surface its parse error
        assert!(infos[0].is_default);
        assert!(!infos[0].valid);
        assert!(infos[0]
            .error
            .as_deref()
            .unwrap_or("")
            .contains("Invalid kubeconfig"));
        // Missing non-default source must still surface "Path does not exist"
        assert!(!infos[1].is_default);
        assert!(!infos[1].valid);
        assert_eq!(infos[1].error.as_deref(), Some("Path does not exist"));
    }
}
