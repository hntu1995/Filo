use std::collections::HashMap;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use chrono::Utc;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tauri::{AppHandle, Emitter};
use walkdir::WalkDir;

use crate::engine::executor::execute_rules_for_file;
use crate::engine::file_info::{is_ignored_file, FileInfo};
use crate::engine::metadata::{detect_duplicates_in_paths, rules_need_duplicate_check};
use crate::models::{ActivityEntry, AppConfig, AppSettings, EngineStatus, RunSummary, WatchedFolder};
use crate::storage::Storage;

#[derive(Debug)]
pub enum WatcherCommand {
    Reload,
    RunAllNow,
    Shutdown,
}

#[derive(Debug, Clone, Default)]
pub struct RuntimeStats {
    pub pending_events: usize,
    pub last_sweep_at: Option<String>,
    pub last_activity_at: Option<String>,
}

#[derive(Clone)]
pub struct WatcherHandle {
    tx: Sender<WatcherCommand>,
}

impl WatcherHandle {
    pub fn reload(&self) {
        let _ = self.tx.send(WatcherCommand::Reload);
    }

    pub fn run_all_now(&self) {
        let _ = self.tx.send(WatcherCommand::RunAllNow);
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(WatcherCommand::Shutdown);
    }
}

#[derive(Debug, Clone)]
struct PendingFile {
    size: u64,
    modified: Option<SystemTime>,
    stable_since: Instant,
}

pub fn spawn_watcher(
    app: AppHandle,
    config: Arc<Mutex<AppConfig>>,
    storage: Arc<Storage>,
    stats: Arc<Mutex<RuntimeStats>>,
) -> WatcherHandle {
    let (cmd_tx, cmd_rx) = mpsc::channel::<WatcherCommand>();
    let (fs_tx, fs_rx) = mpsc::channel::<notify::Result<Event>>();

    thread::spawn(move || {
        watcher_loop(app, config, storage, stats, cmd_rx, fs_tx, fs_rx);
    });

    WatcherHandle { tx: cmd_tx }
}

fn watcher_loop(
    app: AppHandle,
    config: Arc<Mutex<AppConfig>>,
    storage: Arc<Storage>,
    stats: Arc<Mutex<RuntimeStats>>,
    cmd_rx: Receiver<WatcherCommand>,
    fs_tx: Sender<notify::Result<Event>>,
    fs_rx: Receiver<notify::Result<Event>>,
) {
    let mut _watcher = build_watcher(fs_tx.clone(), &config);
    let mut pending: HashMap<(String, PathBuf), PendingFile> = HashMap::new();
    let mut self_cooldown: HashMap<PathBuf, Instant> = HashMap::new();
    let mut last_sweep = Instant::now();

    loop {
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                WatcherCommand::Reload => {
                    _watcher = None;
                    _watcher = build_watcher(fs_tx.clone(), &config);
                    pending.clear();
                    emit_current_status(&app, &config, &stats, 0);
                }
                WatcherCommand::RunAllNow => {
                    let snapshot = config.lock().map(|c| c.clone()).ok();
                    if let Some(cfg) = snapshot {
                        for folder in &cfg.folders {
                            if folder.enabled {
                                let summary = run_folder_pass(
                                    folder,
                                    &cfg.settings,
                                    &storage,
                                    Some(&mut self_cooldown),
                                );
                                emit_run_summary(&app, &stats, &cfg, &summary);
                            }
                        }
                    }
                }
                WatcherCommand::Shutdown => return,
            }
        }

        let cfg_snapshot = match config.lock() {
            Ok(c) => c.clone(),
            Err(_) => {
                thread::sleep(Duration::from_millis(300));
                continue;
            }
        };

        // Drain filesystem events
        while let Ok(ev_res) = fs_rx.try_recv() {
            if cfg_snapshot.settings.paused {
                continue;
            }
            if let Ok(event) = ev_res {
                match event.kind {
                    EventKind::Create(_) | EventKind::Modify(_) => {
                        for path in event.paths {
                            if is_in_cooldown(&path, &self_cooldown) {
                                continue;
                            }
                            if let Some(folder) = find_matching_folder(&path, &cfg_snapshot.folders) {
                                if is_ignored_file(&path, &cfg_snapshot.settings).is_none()
                                    && is_within_folder_depth(&path, folder)
                                {
                                    if let Ok(meta) = fs::metadata(&path) {
                                        pending.insert(
                                            (folder.id.clone(), path),
                                            PendingFile {
                                                size: meta.len(),
                                                modified: meta.modified().ok(),
                                                stable_since: Instant::now(),
                                            },
                                        );
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        // Prune expired cooldown entries
        let now = Instant::now();
        self_cooldown.retain(|_, until| *until > now);

        // Process stabilized pending files
        if !cfg_snapshot.settings.paused && !pending.is_empty() {
            let stability = Duration::from_millis(cfg_snapshot.settings.stability_delay_ms);
            let keys: Vec<(String, PathBuf)> = pending.keys().cloned().collect();
            let mut ready: Vec<(String, PathBuf)> = Vec::new();

            for key in keys {
                let path = &key.1;
                if !path.exists() {
                    pending.remove(&key);
                    continue;
                }
                if let Ok(meta) = fs::metadata(path) {
                    let cur_size = meta.len();
                    let cur_mod = meta.modified().ok();
                    if let Some(entry) = pending.get_mut(&key) {
                        if entry.size != cur_size || entry.modified != cur_mod {
                            entry.size = cur_size;
                            entry.modified = cur_mod;
                            entry.stable_since = now;
                        } else if now.duration_since(entry.stable_since) >= stability {
                            let readable = if meta.is_dir() {
                                true
                            } else {
                                File::open(path).is_ok()
                            };
                            if readable {
                                ready.push(key);
                            }
                        }
                    }
                } else {
                    pending.remove(&key);
                }
            }

            for (folder_id, path) in ready {
                pending.remove(&(folder_id.clone(), path.clone()));
                if let Some(folder) = cfg_snapshot
                    .folders
                    .iter()
                    .find(|f| f.id == folder_id && f.enabled)
                {
                    let root = PathBuf::from(&folder.path);
                    let added_at = storage.record_or_get_added_at(&folder.id, &path).ok();
                    if let Ok(info) = FileInfo::from_path(&path, &root, added_at) {
                        let (entries, touched) =
                            execute_rules_for_file(&info, folder, &cfg_snapshot.settings, &storage);
                        register_cooldown(&mut self_cooldown, touched);
                        if !entries.is_empty() {
                            emit_entries(&app, &stats, &cfg_snapshot, entries);
                        }
                    }
                }
            }
        } else if cfg_snapshot.settings.paused {
            pending.clear();
        }

        // Update pending count
        if let Ok(mut st) = stats.lock() {
            st.pending_events = pending.len();
        }

        // Periodic sweep for time/age-based rules
        let sweep_every = Duration::from_secs(cfg_snapshot.settings.sweep_interval_secs.max(15));
        if !cfg_snapshot.settings.paused && now.duration_since(last_sweep) >= sweep_every {
            last_sweep = now;
            for folder in &cfg_snapshot.folders {
                if folder.enabled {
                    let summary = run_folder_pass(
                        folder,
                        &cfg_snapshot.settings,
                        &storage,
                        Some(&mut self_cooldown),
                    );
                    if !summary.entries.is_empty() {
                        emit_run_summary(&app, &stats, &cfg_snapshot, &summary);
                    }
                }
            }
            if let Ok(mut st) = stats.lock() {
                st.last_sweep_at = Some(Utc::now().to_rfc3339());
            }
            emit_current_status(&app, &config, &stats, pending.len());
        }

        thread::sleep(Duration::from_millis(300));
    }
}

fn build_watcher(
    fs_tx: Sender<notify::Result<Event>>,
    config: &Arc<Mutex<AppConfig>>,
) -> Option<RecommendedWatcher> {
    let mut watcher = notify::recommended_watcher(move |res| {
        let _ = fs_tx.send(res);
    })
    .ok()?;

    if let Ok(cfg) = config.lock() {
        if !cfg.settings.paused {
            for folder in &cfg.folders {
                if folder.enabled {
                    let path = Path::new(&folder.path);
                    if path.exists() {
                        let mode = if folder.recursive {
                            RecursiveMode::Recursive
                        } else {
                            RecursiveMode::NonRecursive
                        };
                        let _ = watcher.watch(path, mode);
                    }
                }
            }
        }
    }
    Some(watcher)
}

pub fn run_folder_pass(
    folder: &WatchedFolder,
    settings: &AppSettings,
    storage: &Storage,
    mut cooldown: Option<&mut HashMap<PathBuf, Instant>>,
) -> RunSummary {
    let root = PathBuf::from(&folder.path);
    let mut summary = RunSummary {
        folder_id: folder.id.clone(),
        folder_name: folder.name.clone(),
        files_scanned: 0,
        files_matched: 0,
        actions_executed: 0,
        errors: 0,
        entries: Vec::new(),
    };

    if !root.exists() {
        return summary;
    }

    let entries = collect_folder_items(&root, folder);
    summary.files_scanned = entries.len();
    let candidate_paths: Vec<PathBuf> = entries
        .into_iter()
        .filter(|p| p.exists() && is_ignored_file(p, settings).is_none())
        .collect();
    let added_map = storage.get_or_record_added_at_batch(&folder.id, &candidate_paths);
    let dup_set = if rules_need_duplicate_check(&folder.rules) {
        Some(detect_duplicates_in_paths(&candidate_paths))
    } else {
        None
    };

    for path in candidate_paths {
        let added_at = added_map.get(&path).copied();
        if let Ok(mut info) = FileInfo::from_path(&path, &root, added_at) {
            if let Some(ref dups) = dup_set {
                info.is_duplicate = Some(dups.contains(&path));
            }
            let (acts, touched) = execute_rules_for_file(&info, folder, settings, storage);
            if let Some(cd) = cooldown.as_deref_mut() {
                register_cooldown(cd, touched);
            }
            if !acts.is_empty() {
                summary.files_matched += 1;
                for a in &acts {
                    if a.status == "error" {
                        summary.errors += 1;
                    } else if a.status == "success" {
                        summary.actions_executed += 1;
                    }
                }
                summary.entries.extend(acts);
            }
        }
    }

    summary
}

pub fn collect_folder_items(root: &Path, folder: &WatchedFolder) -> Vec<PathBuf> {
    if !folder.recursive {
        let mut out = Vec::new();
        if let Ok(rd) = fs::read_dir(root) {
            for entry in rd.flatten() {
                out.push(entry.path());
            }
        }
        return out;
    }

    let max_depth = (folder.max_depth as usize).max(1) + 1;
    let mut out = Vec::new();
    for entry in WalkDir::new(root)
        .min_depth(1)
        .max_depth(max_depth)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        out.push(entry.into_path());
    }
    out
}

fn find_matching_folder<'a>(path: &Path, folders: &'a [WatchedFolder]) -> Option<&'a WatchedFolder> {
    let norm = normalize_str(path);
    folders
        .iter()
        .filter(|f| f.enabled)
        .filter(|f| {
            let root = normalize_str(Path::new(&f.path));
            norm.starts_with(&root) && norm.len() > root.len()
        })
        .max_by_key(|f| f.path.len())
}

fn is_within_folder_depth(path: &Path, folder: &WatchedFolder) -> bool {
    let root = Path::new(&folder.path);
    if let Ok(rel) = path.strip_prefix(root) {
        let depth = rel.components().count();
        if depth == 0 {
            return false;
        }
        if !folder.recursive {
            depth == 1
        } else {
            depth <= (folder.max_depth as usize).max(1) + 1
        }
    } else {
        false
    }
}

fn register_cooldown(map: &mut HashMap<PathBuf, Instant>, paths: Vec<PathBuf>) {
    let until = Instant::now() + Duration::from_secs(5);
    for p in paths {
        map.insert(PathBuf::from(normalize_str(&p)), until);
    }
}

fn is_in_cooldown(path: &Path, map: &HashMap<PathBuf, Instant>) -> bool {
    let key = PathBuf::from(normalize_str(path));
    map.get(&key)
        .map(|until| *until > Instant::now())
        .unwrap_or(false)
}

fn normalize_str(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

fn emit_entries(
    app: &AppHandle,
    stats: &Arc<Mutex<RuntimeStats>>,
    cfg: &AppConfig,
    entries: Vec<ActivityEntry>,
) {
    if let Ok(mut st) = stats.lock() {
        st.last_activity_at = entries.last().map(|e| e.timestamp.clone());
    }
    for entry in &entries {
        let _ = app.emit("filo://activity", entry);
    }
    emit_snapshot_status(app, cfg, stats);
}

fn emit_run_summary(
    app: &AppHandle,
    stats: &Arc<Mutex<RuntimeStats>>,
    cfg: &AppConfig,
    summary: &RunSummary,
) {
    if !summary.entries.is_empty() {
        emit_entries(app, stats, cfg, summary.entries.clone());
    }
}

fn emit_current_status(
    app: &AppHandle,
    config: &Arc<Mutex<AppConfig>>,
    stats: &Arc<Mutex<RuntimeStats>>,
    pending_count: usize,
) {
    if let Ok(cfg) = config.lock() {
        if let Ok(mut st) = stats.lock() {
            st.pending_events = pending_count;
        }
        emit_snapshot_status(app, &cfg, stats);
    }
}

fn emit_snapshot_status(app: &AppHandle, cfg: &AppConfig, stats: &Arc<Mutex<RuntimeStats>>) {
    let st = stats.lock().map(|s| s.clone()).unwrap_or_default();
    let status = EngineStatus {
        paused: cfg.settings.paused,
        watched_folder_count: cfg.folders.len(),
        active_folder_count: cfg.folders.iter().filter(|f| f.enabled).count(),
        pending_events: st.pending_events,
        last_sweep_at: st.last_sweep_at,
        last_activity_at: st.last_activity_at,
    };
    let _ = app.emit("filo://status", &status);
}
