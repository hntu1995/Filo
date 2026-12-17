use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, State};

use crate::ai_generator::{generate_with_ai, list_available_models};
use crate::autostart::set_autostart;
use crate::dir_scanner::{
    recommend_rules_with_ai as run_ai_recommendations,
    scan_directory_recommendations as run_dir_scan_recommendations,
};
use crate::engine::executor::evaluate_folder_rules_for_file;
use crate::engine::file_info::FileInfo;
use crate::models::{
    ActivityEntry, AiModelOption, AiProvider, AiSettings, AppConfig, AppSettings, DirScanResult,
    DirScanSummary, EngineStatus, FilePreviewResult, GeneratedRulesResult, Rule,
    RuleRecommendation, RuleTemplate, RunSummary, SampleFilesSummary, SuggestedFolder,
    WatchedFolder,
};
use crate::nl_parser::parse_plain_english;
use crate::sample_analyzer::{analyze_sample_files as run_sample_analysis, verify_generated_rules};
use crate::storage::Storage;
use crate::templates::builtin_templates;
use crate::watcher::{collect_folder_items, run_folder_pass, RuntimeStats, WatcherHandle};

pub struct AppState {
    pub config: Arc<Mutex<AppConfig>>,
    pub storage: Arc<Storage>,
    pub watcher: WatcherHandle,
    pub stats: Arc<Mutex<RuntimeStats>>,
}

impl AppState {
    pub fn emit_status(&self, app: &AppHandle, paused_override: bool) {
        if let Ok(cfg) = self.config.lock() {
            let st = self.stats.lock().map(|s| s.clone()).unwrap_or_default();
            let status = EngineStatus {
                paused: paused_override,
                watched_folder_count: cfg.folders.len(),
                active_folder_count: cfg.folders.iter().filter(|f| f.enabled).count(),
                pending_events: st.pending_events,
                last_sweep_at: st.last_sweep_at,
                last_activity_at: st.last_activity_at,
            };
            let _ = app.emit("filo://status", &status);
        }
    }
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    state
        .config
        .lock()
        .map(|c| c.clone())
        .map_err(|_| "Config mutex poisoned".to_string())
}

fn watcher_topology_changed(prev: &AppConfig, next: &AppConfig) -> bool {
    if prev.settings.paused != next.settings.paused || prev.folders.len() != next.folders.len() {
        return true;
    }
    prev.folders.iter().zip(next.folders.iter()).any(|(a, b)| {
        a.id != b.id
            || a.path != b.path
            || a.enabled != b.enabled
            || a.recursive != b.recursive
            || a.max_depth != b.max_depth
    })
}

#[tauri::command]
pub async fn save_config(
    config: AppConfig,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let (topology_changed, paused) = {
        let mut guard = state
            .config
            .lock()
            .map_err(|_| "Config mutex poisoned".to_string())?;
        let changed = watcher_topology_changed(&guard, &config);
        *guard = config.clone();
        (changed, config.settings.paused)
    };

    let storage = Arc::clone(&state.storage);
    let to_save = config.clone();
    tauri::async_runtime::spawn_blocking(move || storage.save_config(&to_save))
        .await
        .map_err(|e| format!("Save config task failed: {}", e))??;

    if topology_changed {
        state.watcher.reload();
    }
    state.emit_status(&app, paused);
    Ok(config)
}

#[tauri::command]
pub async fn update_settings(
    settings: AppSettings,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let (updated, prev_autostart, reload_watcher) = {
        let mut guard = state
            .config
            .lock()
            .map_err(|_| "Config mutex poisoned".to_string())?;
        let prev_auto = guard.settings.start_with_windows;
        let paused_changed = guard.settings.paused != settings.paused;
        guard.settings = settings.clone();
        (guard.clone(), prev_auto, paused_changed)
    };

    let storage = Arc::clone(&state.storage);
    let to_save = updated.clone();
    let next_autostart = settings.start_with_windows;
    tauri::async_runtime::spawn_blocking(move || {
        storage.save_config(&to_save)?;
        if prev_autostart != next_autostart {
            let _ = set_autostart(next_autostart);
        }
        Ok::<(), String>(())
    })
    .await
    .map_err(|e| format!("Update settings task failed: {}", e))??;

    if reload_watcher {
        state.watcher.reload();
    }
    state.emit_status(&app, settings.paused);
    Ok(updated)
}

#[tauri::command]
pub async fn set_paused(
    paused: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<EngineStatus, String> {
    let cfg = {
        let mut guard = state
            .config
            .lock()
            .map_err(|_| "Config mutex poisoned".to_string())?;
        guard.settings.paused = paused;
        guard.clone()
    };

    let storage = Arc::clone(&state.storage);
    tauri::async_runtime::spawn_blocking(move || storage.save_config(&cfg))
        .await
        .map_err(|e| format!("Pause toggle task failed: {}", e))??;

    state.watcher.reload();
    state.emit_status(&app, paused);
    get_engine_status(state)
}

#[tauri::command]
pub fn get_engine_status(state: State<'_, AppState>) -> Result<EngineStatus, String> {
    let cfg = state
        .config
        .lock()
        .map_err(|_| "Config mutex poisoned".to_string())?;
    let st = state.stats.lock().map(|s| s.clone()).unwrap_or_default();
    Ok(EngineStatus {
        paused: cfg.settings.paused,
        watched_folder_count: cfg.folders.len(),
        active_folder_count: cfg.folders.iter().filter(|f| f.enabled).count(),
        pending_events: st.pending_events,
        last_sweep_at: st.last_sweep_at,
        last_activity_at: st.last_activity_at,
    })
}

#[tauri::command]
pub fn get_templates() -> Vec<RuleTemplate> {
    builtin_templates()
}

#[tauri::command]
pub fn get_default_folders() -> Vec<SuggestedFolder> {
    let candidates = [
        ("Downloads", dirs::download_dir()),
        ("Desktop", dirs::desktop_dir()),
        ("Documents", dirs::document_dir()),
        ("Pictures", dirs::picture_dir()),
    ];
    candidates
        .into_iter()
        .filter_map(|(name, opt)| {
            opt.map(|p| SuggestedFolder {
                name: name.to_string(),
                exists: p.exists(),
                path: p.to_string_lossy().to_string(),
            })
        })
        .collect()
}

#[tauri::command]
pub fn export_rules_json(state: State<'_, AppState>) -> Result<String, String> {
    let cfg = state
        .config
        .lock()
        .map_err(|_| "Config mutex poisoned".to_string())?;
    serde_json::to_string_pretty(&*cfg).map_err(|e| format!("Failed to export JSON: {}", e))
}

#[tauri::command]
pub fn import_rules_json(
    json: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppConfig, String> {
    let parsed: AppConfig =
        serde_json::from_str(&json).map_err(|e| format!("Invalid rules JSON: {}", e))?;
    state.storage.save_config(&parsed)?;
    let paused = parsed.settings.paused;
    {
        let mut guard = state
            .config
            .lock()
            .map_err(|_| "Config mutex poisoned".to_string())?;
        *guard = parsed.clone();
    }
    state.watcher.reload();
    state.emit_status(&app, paused);
    Ok(parsed)
}

#[tauri::command]
pub async fn preview_folder(
    folder: WatchedFolder,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<Vec<FilePreviewResult>, String> {
    let settings = state
        .config
        .lock()
        .map(|c| c.settings.clone())
        .map_err(|_| "Config mutex poisoned".to_string())?;
    let storage = Arc::clone(&state.storage);

    tauri::async_runtime::spawn_blocking(move || {
        let root = PathBuf::from(&folder.path);
        if !root.exists() {
            return Err(format!("Folder '{}' does not exist", folder.path));
        }

        let items = collect_folder_items(&root, &folder);
        let max_items = limit.unwrap_or(200);
        let preview_paths: Vec<PathBuf> = items.into_iter().take(max_items).collect();
        let dup_set = if crate::engine::metadata::rules_need_duplicate_check(&folder.rules) {
            Some(crate::engine::metadata::detect_duplicates_in_paths(&preview_paths))
        } else {
            None
        };
        let mut results = Vec::new();

        for path in preview_paths {
            let added_at = storage.get_added_at_readonly(&folder.id, &path);
            if let Ok(mut info) = FileInfo::from_path(&path, &root, added_at) {
                if let Some(ref dups) = dup_set {
                    info.is_duplicate = Some(dups.contains(&path));
                }
                results.push(evaluate_folder_rules_for_file(
                    &info,
                    &folder.rules,
                    &settings,
                ));
            }
        }

        Ok(results)
    })
    .await
    .map_err(|e| format!("Preview task failed: {}", e))?
}

#[tauri::command]
pub async fn test_rule_on_file(
    folder_path: String,
    file_path: String,
    rule: Rule,
    state: State<'_, AppState>,
) -> Result<FilePreviewResult, String> {
    let settings = state
        .config
        .lock()
        .map(|c| c.settings.clone())
        .map_err(|_| "Config mutex poisoned".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        let root = PathBuf::from(&folder_path);
        let target = PathBuf::from(&file_path);
        if !target.exists() {
            return Err(format!("File '{}' does not exist", file_path));
        }
        let info = FileInfo::from_path(&target, &root, None)?;
        let mut test_rule = rule;
        test_rule.enabled = true;
        Ok(evaluate_folder_rules_for_file(
            &info,
            &[test_rule],
            &settings,
        ))
    })
    .await
    .map_err(|e| format!("Test rule task failed: {}", e))?
}

#[tauri::command]
pub async fn list_folder_sample_files(
    folder_path: String,
    limit: Option<usize>,
) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let root = PathBuf::from(&folder_path);
        let max_items = limit.unwrap_or(30);
        let mut out = Vec::with_capacity(max_items.min(128));
        let Ok(rd) = std::fs::read_dir(&root) else {
            return Ok(out);
        };
        for entry in rd.flatten() {
            if entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
                out.push(entry.path().to_string_lossy().to_string());
                if out.len() >= max_items {
                    break;
                }
            }
        }
        Ok(out)
    })
    .await
    .map_err(|e| format!("List sample files task failed: {}", e))?
}

#[tauri::command]
pub async fn run_folder_now(
    folder_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<RunSummary, String> {
    let cfg = state
        .config
        .lock()
        .map(|c| c.clone())
        .map_err(|_| "Config mutex poisoned".to_string())?;
    let folder = cfg
        .folders
        .iter()
        .find(|f| f.id == folder_id)
        .cloned()
        .ok_or_else(|| format!("Watched folder '{}' not found", folder_id))?;
    let storage = Arc::clone(&state.storage);
    let paused = cfg.settings.paused;
    let settings = cfg.settings.clone();

    let summary = tauri::async_runtime::spawn_blocking(move || {
        run_folder_pass(&folder, &settings, &storage, None)
    })
    .await
    .map_err(|e| format!("Run folder task failed: {}", e))?;

    for entry in &summary.entries {
        let _ = app.emit("filo://activity", entry);
    }
    state.emit_status(&app, paused);
    Ok(summary)
}

#[tauri::command]
pub async fn run_all_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<RunSummary>, String> {
    let cfg = state
        .config
        .lock()
        .map(|c| c.clone())
        .map_err(|_| "Config mutex poisoned".to_string())?;
    let storage = Arc::clone(&state.storage);
    let paused = cfg.settings.paused;

    let summaries = tauri::async_runtime::spawn_blocking(move || {
        let mut summaries = Vec::new();
        for folder in &cfg.folders {
            if folder.enabled {
                summaries.push(run_folder_pass(folder, &cfg.settings, &storage, None));
            }
        }
        summaries
    })
    .await
    .map_err(|e| format!("Run all task failed: {}", e))?;

    for summary in &summaries {
        for entry in &summary.entries {
            let _ = app.emit("filo://activity", entry);
        }
    }
    state.emit_status(&app, paused);
    Ok(summaries)
}

#[tauri::command]
pub async fn get_activity(
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> Result<Vec<ActivityEntry>, String> {
    let storage = Arc::clone(&state.storage);
    tauri::async_runtime::spawn_blocking(move || storage.list_activity(limit.unwrap_or(200)))
        .await
        .map_err(|e| format!("Activity query task failed: {}", e))?
}

#[tauri::command]
pub async fn undo_activity(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<ActivityEntry, String> {
    let storage = Arc::clone(&state.storage);
    let entry = tauri::async_runtime::spawn_blocking(move || storage.undo_activity(&id))
        .await
        .map_err(|e| format!("Undo task failed: {}", e))??;
    let _ = app.emit("filo://activity", &entry);
    Ok(entry)
}

#[tauri::command]
pub fn clear_activity(state: State<'_, AppState>) -> Result<(), String> {
    state.storage.clear_activity()
}

#[tauri::command]
pub fn reveal_in_explorer(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    #[cfg(windows)]
    {
        let mut cmd = Command::new("explorer");
        if p.is_file() {
            cmd.args(["/select,", &path]);
        } else {
            cmd.arg(&path);
        }
        cmd.spawn()
            .map_err(|e| format!("Failed to open Explorer: {}", e))?;
        return Ok(());
    }
    #[cfg(not(windows))]
    {
        let _ = p;
        Ok(())
    }
}

#[tauri::command]
pub async fn analyze_sample_files(
    folder_path: String,
    file_paths: Vec<String>,
    state: State<'_, AppState>,
) -> Result<SampleFilesSummary, String> {
    let settings = state
        .config
        .lock()
        .map(|c| c.settings.clone())
        .map_err(|_| "Config mutex poisoned".to_string())?;
    tauri::async_runtime::spawn_blocking(move || {
        run_sample_analysis(&folder_path, &file_paths, &settings)
    })
    .await
    .map_err(|e| format!("Failed to analyze sample files: {}", e))
}

#[tauri::command]
pub async fn generate_rules_from_text(
    prompt: String,
    folder_name: Option<String>,
    folder_path: Option<String>,
    sample_files: Option<Vec<String>>,
    mode: String,
    state: State<'_, AppState>,
) -> Result<GeneratedRulesResult, String> {
    let cfg = state
        .config
        .lock()
        .map(|c| c.clone())
        .map_err(|_| "Config mutex poisoned".to_string())?;
    let ai_settings = cfg.settings.ai.clone();

    let ai_configured = match ai_settings.provider {
        AiProvider::None => false,
        AiProvider::Ollama => true,
        AiProvider::Gemini | AiProvider::OpenAiCompatible => !ai_settings.api_key.trim().is_empty(),
    };

    let sample_list = sample_files.unwrap_or_default();
    let folder_obj = folder_path
        .as_deref()
        .and_then(|fp| {
            cfg.folders
                .iter()
                .find(|f| f.path.eq_ignore_ascii_case(fp))
                .cloned()
        });

    tauri::async_runtime::spawn_blocking(move || {
        let sample_summary = if !sample_list.is_empty() {
            Some(run_sample_analysis(
                folder_path.as_deref().unwrap_or(""),
                &sample_list,
                &cfg.settings,
            ))
        } else {
            None
        };

        let mut res = match mode.as_str() {
            "offline" => {
                parse_plain_english(&prompt, folder_path.as_deref(), sample_summary.as_ref())
            }
            "ai" => {
                if !ai_configured {
                    return Err("AI provider is not configured. Open Settings to select Gemini, OpenAI-compatible, or Ollama.".into());
                }
                generate_with_ai(
                    &prompt,
                    folder_name.as_deref(),
                    folder_path.as_deref(),
                    sample_summary.as_ref(),
                    &ai_settings,
                )?
            }
            _ => {
                if ai_configured {
                    match generate_with_ai(
                        &prompt,
                        folder_name.as_deref(),
                        folder_path.as_deref(),
                        sample_summary.as_ref(),
                        &ai_settings,
                    ) {
                        Ok(r) => r,
                        Err(err) => {
                            let mut fallback = parse_plain_english(
                                &prompt,
                                folder_path.as_deref(),
                                sample_summary.as_ref(),
                            );
                            fallback.warnings.insert(
                                0,
                                format!(
                                    "AI generation failed ({}); used built-in offline parser instead.",
                                    err
                                ),
                            );
                            fallback
                        }
                    }
                } else {
                    parse_plain_english(&prompt, folder_path.as_deref(), sample_summary.as_ref())
                }
            }
        };

        res.verifications = verify_generated_rules(
            folder_obj.as_ref(),
            folder_path.as_deref(),
            &sample_list,
            &res.rules,
            &cfg.settings,
        );
        res.sample_summary = sample_summary;
        Ok(res)
    })
    .await
    .map_err(|e| format!("Rule generation task failed: {}", e))?
}

#[tauri::command]
pub async fn list_ai_models(ai: AiSettings) -> Result<Vec<AiModelOption>, String> {
    tauri::async_runtime::spawn_blocking(move || list_available_models(&ai))
        .await
        .map_err(|e| format!("Failed to list AI models: {}", e))?
}

#[tauri::command]
pub async fn scan_directory_recommendations(
    folder_path: String,
    recursive: bool,
    max_depth: Option<u32>,
    existing_rules: Vec<Rule>,
    state: State<'_, AppState>,
) -> Result<DirScanResult, String> {
    let settings = state
        .config
        .lock()
        .map(|c| c.settings.clone())
        .map_err(|_| "Config mutex poisoned".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        run_dir_scan_recommendations(
            &folder_path,
            recursive,
            max_depth,
            &existing_rules,
            &settings,
        )
    })
    .await
    .map_err(|e| format!("Directory scan task failed: {}", e))?
}

#[tauri::command]
pub async fn recommend_rules_with_ai(
    folder_path: String,
    summary: DirScanSummary,
    existing_rules: Vec<Rule>,
    state: State<'_, AppState>,
) -> Result<Vec<RuleRecommendation>, String> {
    let settings = state
        .config
        .lock()
        .map(|c| c.settings.clone())
        .map_err(|_| "Config mutex poisoned".to_string())?;

    tauri::async_runtime::spawn_blocking(move || {
        run_ai_recommendations(&folder_path, &summary, &existing_rules, &settings)
    })
    .await
    .map_err(|e| format!("AI recommendation task failed: {}", e))?
}
