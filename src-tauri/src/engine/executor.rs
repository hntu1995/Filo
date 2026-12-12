use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::Utc;
use uuid::Uuid;
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

use crate::engine::evaluator::evaluate_rule_conditions;
use crate::engine::file_info::{is_ignored_file, FileInfo};
use crate::engine::tokens::{
    expand_tokens, resolve_destination_path, sanitize_filename_segment, sanitize_relative_subpath,
    TokenContext,
};
use crate::models::{
    Action, ActivityEntry, AppSettings, ConflictPolicy, FilePreviewResult, PlannedAction, Rule,
    RuleEvalResult, WatchedFolder,
};
use crate::storage::Storage;

pub fn evaluate_folder_rules_for_file(
    file: &FileInfo,
    rules: &[Rule],
    settings: &AppSettings,
) -> FilePreviewResult {
    if let Some(reason) = is_ignored_file(&file.path, settings) {
        return FilePreviewResult {
            source_path: file.path.to_string_lossy().to_string(),
            file_name: file.full_name.clone(),
            kind: file.kind,
            size_bytes: file.size_bytes,
            matched: false,
            matched_rule_names: Vec::new(),
            final_target_path: None,
            rule_results: Vec::new(),
            ignored_reason: Some(reason),
        };
    }

    let mut current_file = file.clone();
    let mut matched_rule_names = Vec::new();
    let mut rule_results = Vec::new();
    let mut any_matched = false;
    let mut final_target_path: Option<String> = None;

    for rule in rules {
        if !rule.enabled {
            continue;
        }
        let eval =
            evaluate_rule_conditions(rule.match_mode, &rule.conditions, &current_file, settings);

        let mut planned_actions = Vec::new();
        let mut continue_matching = false;

        if eval.matched {
            any_matched = true;
            matched_rule_names.push(rule.name.clone());

            let token_ctx = TokenContext {
                captures: eval.captures.clone(),
                counter: 1,
            };

            for action in &rule.actions {
                match action {
                    Action::ContinueMatching { .. } => {
                        continue_matching = true;
                        planned_actions.push(PlannedAction {
                            action_type: "continueMatching".into(),
                            description: "Continue evaluating subsequent rules".into(),
                            source_path: current_file.path.to_string_lossy().to_string(),
                            target_path: None,
                            warning: None,
                        });
                    }
                    other => {
                        let (planned, next_virtual_path) =
                            plan_action(other, &current_file, &token_ctx);
                        if let Some(next_path) = next_virtual_path {
                            final_target_path = Some(next_path.to_string_lossy().to_string());
                            current_file = current_file.with_updated_path(next_path);
                        }
                        planned_actions.push(planned);
                    }
                }
            }
        }

        let stopped_after = eval.matched && !continue_matching;
        rule_results.push(RuleEvalResult {
            rule_id: rule.id.clone(),
            rule_name: rule.name.clone(),
            matched: eval.matched,
            condition_results: eval.condition_results,
            planned_actions,
            stopped_after,
        });

        if stopped_after {
            break;
        }
    }

    FilePreviewResult {
        source_path: file.path.to_string_lossy().to_string(),
        file_name: file.full_name.clone(),
        kind: file.kind,
        size_bytes: file.size_bytes,
        matched: any_matched,
        matched_rule_names,
        final_target_path,
        rule_results,
        ignored_reason: None,
    }
}

fn plan_action(
    action: &Action,
    file: &FileInfo,
    ctx: &TokenContext,
) -> (PlannedAction, Option<PathBuf>) {
    let source_str = file.path.to_string_lossy().to_string();
    match action {
        Action::Move {
            destination,
            conflict_policy,
            ..
        } => {
            let expanded = expand_tokens(destination, file, ctx);
            let target_dir = resolve_destination_path(&file.folder_root, &expanded);
            let target_path = target_dir.join(&file.full_name);
            let self_nested = is_same_or_descendant(&file.path, &target_path);
            let resolved = if self_nested {
                None
            } else {
                preview_conflict_path(&file.path, &target_path, *conflict_policy)
            };
            let warning = if destination.trim().is_empty() {
                Some("Destination folder is empty".into())
            } else if self_nested {
                Some("Skipped: cannot move a folder into itself".into())
            } else {
                None
            };
            (
                PlannedAction {
                    action_type: "move".into(),
                    description: format!("Move to {}", target_dir.display()),
                    source_path: source_str,
                    target_path: resolved.as_ref().map(|p| p.to_string_lossy().to_string()),
                    warning,
                },
                resolved,
            )
        }
        Action::Copy {
            destination,
            conflict_policy,
            ..
        } => {
            let expanded = expand_tokens(destination, file, ctx);
            let target_dir = resolve_destination_path(&file.folder_root, &expanded);
            let target_path = target_dir.join(&file.full_name);
            let self_nested = is_same_or_descendant(&file.path, &target_path);
            let resolved = if self_nested {
                None
            } else {
                preview_conflict_path(&file.path, &target_path, *conflict_policy)
            };
            (
                PlannedAction {
                    action_type: "copy".into(),
                    description: format!("Copy to {}", target_dir.display()),
                    source_path: source_str,
                    target_path: resolved.map(|p| p.to_string_lossy().to_string()),
                    warning: if destination.trim().is_empty() {
                        Some("Destination folder is empty".into())
                    } else if self_nested {
                        Some("Skipped: cannot copy a folder into itself".into())
                    } else {
                        None
                    },
                },
                None,
            )
        }
        Action::Rename {
            pattern,
            conflict_policy,
            ..
        } => {
            let expanded = expand_tokens(pattern, file, ctx);
            let clean_name = sanitize_filename_segment(&expanded);
            let parent = file.path.parent().unwrap_or(&file.folder_root);
            let target_path = parent.join(&clean_name);
            let resolved = preview_conflict_path(&file.path, &target_path, *conflict_policy);
            (
                PlannedAction {
                    action_type: "rename".into(),
                    description: format!("Rename to {}", clean_name),
                    source_path: source_str,
                    target_path: resolved.as_ref().map(|p| p.to_string_lossy().to_string()),
                    warning: if pattern.trim().is_empty() {
                        Some("Rename pattern is empty".into())
                    } else {
                        None
                    },
                },
                resolved,
            )
        }
        Action::SortIntoSubfolder {
            pattern,
            conflict_policy,
            ..
        } => {
            let expanded = expand_tokens(pattern, file, ctx);
            let rel = sanitize_relative_subpath(&expanded);
            let target_dir = file.folder_root.join(&rel);
            let target_path = target_dir.join(&file.full_name);
            let self_nested = is_same_or_descendant(&file.path, &target_path);
            let resolved = if self_nested {
                None
            } else {
                preview_conflict_path(&file.path, &target_path, *conflict_policy)
            };
            (
                PlannedAction {
                    action_type: "sortIntoSubfolder".into(),
                    description: format!("Sort into subfolder '{}'", rel.display()),
                    source_path: source_str,
                    target_path: resolved.as_ref().map(|p| p.to_string_lossy().to_string()),
                    warning: if rel.as_os_str().is_empty() {
                        Some("Subfolder pattern resolves to empty path".into())
                    } else if self_nested {
                        Some("Skipped: cannot move a folder into itself".into())
                    } else {
                        None
                    },
                },
                resolved,
            )
        }
        Action::Trash { .. } => (
            PlannedAction {
                action_type: "trash".into(),
                description: "Move to Windows Recycle Bin".into(),
                source_path: source_str,
                target_path: None,
                warning: None,
            },
            None,
        ),
        Action::DeletePermanently { confirmed, .. } => (
            PlannedAction {
                action_type: "deletePermanently".into(),
                description: "Delete permanently".into(),
                source_path: source_str,
                target_path: None,
                warning: if !confirmed {
                    Some("Requires permanent delete confirmation checkbox".into())
                } else {
                    Some("Irreversible deletion".into())
                },
            },
            None,
        ),
        Action::ArchiveZip {
            destination_pattern,
            delete_original,
            conflict_policy,
            ..
        } => {
            let expanded = expand_tokens(destination_pattern, file, ctx);
            let mut zip_target = resolve_destination_path(&file.folder_root, &expanded);
            if zip_target.extension().and_then(|e| e.to_str()) != Some("zip") {
                let name = zip_target
                    .file_name()
                    .map(|s| format!("{}.zip", s.to_string_lossy()))
                    .unwrap_or_else(|| format!("{}.zip", file.name));
                zip_target.set_file_name(sanitize_filename_segment(&name));
            }
            let self_nested = is_same_or_descendant(&file.path, &zip_target);
            let resolved = if self_nested {
                None
            } else {
                preview_conflict_path(&file.path, &zip_target, *conflict_policy)
            };
            let suffix = if *delete_original {
                " (and trash original)"
            } else {
                ""
            };
            (
                PlannedAction {
                    action_type: "archiveZip".into(),
                    description: format!("Archive to ZIP{}", suffix),
                    source_path: source_str,
                    target_path: resolved.as_ref().map(|p| p.to_string_lossy().to_string()),
                    warning: if self_nested {
                        Some("Skipped: cannot archive a folder into itself".into())
                    } else {
                        None
                    },
                },
                if *delete_original { resolved } else { None },
            )
        }
        Action::RunCommand { command, args, .. } => (
            PlannedAction {
                action_type: "runCommand".into(),
                description: format!("Run '{} {}'", command, args).trim().to_string(),
                source_path: source_str,
                target_path: None,
                warning: if command.trim().is_empty() {
                    Some("Command path is empty".into())
                } else {
                    None
                },
            },
            None,
        ),
        Action::ContinueMatching { .. } => (
            PlannedAction {
                action_type: "continueMatching".into(),
                description: "Continue matching rules".into(),
                source_path: source_str,
                target_path: None,
                warning: None,
            },
            None,
        ),
    }
}

pub fn execute_rules_for_file(
    file: &FileInfo,
    folder: &WatchedFolder,
    settings: &AppSettings,
    storage: &Storage,
) -> (Vec<ActivityEntry>, Vec<PathBuf>) {
    let mut entries = Vec::new();
    let mut touched_paths = Vec::new();

    if is_ignored_file(&file.path, settings).is_some() {
        return (entries, touched_paths);
    }

    let mut current_file = file.clone();

    for rule in &folder.rules {
        if !rule.enabled {
            continue;
        }
        if !current_file.path.exists() {
            break;
        }

        let eval =
            evaluate_rule_conditions(rule.match_mode, &rule.conditions, &current_file, settings);
        if !eval.matched {
            continue;
        }

        let ctx = TokenContext {
            captures: eval.captures,
            counter: 1,
        };
        let mut continue_matching = false;

        for action in &rule.actions {
            if let Action::ContinueMatching { .. } = action {
                continue_matching = true;
                continue;
            }
            if !current_file.path.exists() {
                break;
            }

            let (entry, next_path, touched) =
                execute_single_action(action, &current_file, folder, rule, &ctx);
            touched_paths.extend(touched);
            let _ = storage.insert_activity(&entry);
            entries.push(entry);

            if let Some(np) = next_path {
                current_file = current_file.with_updated_path(np);
            }
        }

        if !continue_matching {
            break;
        }
    }

    (entries, touched_paths)
}

fn execute_single_action(
    action: &Action,
    file: &FileInfo,
    folder: &WatchedFolder,
    rule: &Rule,
    ctx: &TokenContext,
) -> (ActivityEntry, Option<PathBuf>, Vec<PathBuf>) {
    let source = &file.path;
    let source_str = source.to_string_lossy().to_string();
    let mut touched = Vec::new();

    let make_entry = |action_type: &str,
                      target: Option<&Path>,
                      status: &str,
                      message: String,
                      can_undo: bool| ActivityEntry {
        id: Uuid::new_v4().to_string(),
        timestamp: Utc::now().to_rfc3339(),
        folder_id: folder.id.clone(),
        folder_name: folder.name.clone(),
        rule_id: rule.id.clone(),
        rule_name: rule.name.clone(),
        action_type: action_type.to_string(),
        source_path: source_str.clone(),
        target_path: target.map(|p| p.to_string_lossy().to_string()),
        status: status.to_string(),
        message,
        can_undo,
        undone: false,
    };

    match action {
        Action::Move {
            destination,
            conflict_policy,
            ..
        } => {
            if destination.trim().is_empty() {
                return (
                    make_entry("move", None, "error", "Destination path is empty".into(), false),
                    None,
                    touched,
                );
            }
            let expanded = expand_tokens(destination, file, ctx);
            let target_dir = resolve_destination_path(&file.folder_root, &expanded);
            let raw_target = target_dir.join(&file.full_name);
            run_move_like("move", source, &raw_target, *conflict_policy, &make_entry, &mut touched)
        }
        Action::SortIntoSubfolder {
            pattern,
            conflict_policy,
            ..
        } => {
            let expanded = expand_tokens(pattern, file, ctx);
            let rel = sanitize_relative_subpath(&expanded);
            if rel.as_os_str().is_empty() {
                return (
                    make_entry(
                        "sortIntoSubfolder",
                        None,
                        "error",
                        "Subfolder pattern resolved to empty path".into(),
                        false,
                    ),
                    None,
                    touched,
                );
            }
            let target_dir = file.folder_root.join(&rel);
            let raw_target = target_dir.join(&file.full_name);
            run_move_like(
                "sortIntoSubfolder",
                source,
                &raw_target,
                *conflict_policy,
                &make_entry,
                &mut touched,
            )
        }
        Action::Rename {
            pattern,
            conflict_policy,
            ..
        } => {
            if pattern.trim().is_empty() {
                return (
                    make_entry("rename", None, "error", "Rename pattern is empty".into(), false),
                    None,
                    touched,
                );
            }
            let expanded = expand_tokens(pattern, file, ctx);
            let clean_name = sanitize_filename_segment(&expanded);
            let parent = source.parent().unwrap_or(&file.folder_root);
            let raw_target = parent.join(&clean_name);
            run_move_like(
                "rename",
                source,
                &raw_target,
                *conflict_policy,
                &make_entry,
                &mut touched,
            )
        }
        Action::Copy {
            destination,
            conflict_policy,
            ..
        } => {
            if destination.trim().is_empty() {
                return (
                    make_entry("copy", None, "error", "Destination path is empty".into(), false),
                    None,
                    touched,
                );
            }
            let expanded = expand_tokens(destination, file, ctx);
            let target_dir = resolve_destination_path(&file.folder_root, &expanded);
            let raw_target = target_dir.join(&file.full_name);

            if is_same_or_descendant(source, &raw_target) {
                return (
                    make_entry(
                        "copy",
                        Some(&raw_target),
                        "skipped",
                        "Cannot copy a folder into itself".into(),
                        false,
                    ),
                    None,
                    touched,
                );
            }

            let resolved = match resolve_conflict(source, &raw_target, *conflict_policy) {
                Ok(Some(p)) => p,
                Ok(None) => {
                    return (
                        make_entry(
                            "copy",
                            Some(&raw_target),
                            "skipped",
                            "Skipped existing file at destination".into(),
                            false,
                        ),
                        None,
                        touched,
                    );
                }
                Err(e) => {
                    return (make_entry("copy", None, "error", e, false), None, touched);
                }
            };

            if is_same_or_descendant(source, &resolved) {
                return (
                    make_entry(
                        "copy",
                        Some(&resolved),
                        "skipped",
                        "Cannot copy a folder into itself".into(),
                        false,
                    ),
                    None,
                    touched,
                );
            }

            if let Some(parent) = resolved.parent() {
                if let Err(e) = fs::create_dir_all(parent) {
                    return (
                        make_entry(
                            "copy",
                            Some(&resolved),
                            "error",
                            format!("Failed to create destination folder: {}", e),
                            false,
                        ),
                        None,
                        touched,
                    );
                }
            }

            let res = if source.is_dir() {
                copy_dir_all(source, &resolved)
            } else {
                fs::copy(source, &resolved).map(|_| ())
            };
            match res {
                Ok(()) => {
                    touched.push(resolved.clone());
                    (
                        make_entry(
                            "copy",
                            Some(&resolved),
                            "success",
                            format!("Copied to '{}'", resolved.display()),
                            true,
                        ),
                        None,
                        touched,
                    )
                }
                Err(e) => (
                    make_entry(
                        "copy",
                        Some(&resolved),
                        "error",
                        format!("Copy failed: {}", e),
                        false,
                    ),
                    None,
                    touched,
                ),
            }
        }
        Action::Trash { .. } => match trash::delete(source) {
            Ok(()) => {
                touched.push(source.clone());
                (
                    make_entry(
                        "trash",
                        None,
                        "success",
                        format!("Moved '{}' to Recycle Bin", file.full_name),
                        false,
                    ),
                    None,
                    touched,
                )
            }
            Err(e) => (
                make_entry(
                    "trash",
                    None,
                    "error",
                    format!("Failed to move to Recycle Bin: {}", e),
                    false,
                ),
                None,
                touched,
            ),
        },
        Action::DeletePermanently { confirmed, .. } => {
            if !confirmed {
                return (
                    make_entry(
                        "deletePermanently",
                        None,
                        "skipped",
                        "Skipped: permanent delete not confirmed in rule".into(),
                        false,
                    ),
                    None,
                    touched,
                );
            }
            let res = if source.is_dir() {
                fs::remove_dir_all(source)
            } else {
                fs::remove_file(source)
            };
            match res {
                Ok(()) => {
                    touched.push(source.clone());
                    (
                        make_entry(
                            "deletePermanently",
                            None,
                            "success",
                            format!("Permanently deleted '{}'", file.full_name),
                            false,
                        ),
                        None,
                        touched,
                    )
                }
                Err(e) => (
                    make_entry(
                        "deletePermanently",
                        None,
                        "error",
                        format!("Permanent delete failed: {}", e),
                        false,
                    ),
                    None,
                    touched,
                ),
            }
        }
        Action::ArchiveZip {
            destination_pattern,
            delete_original,
            conflict_policy,
            ..
        } => {
            let expanded = expand_tokens(destination_pattern, file, ctx);
            let mut raw_target = resolve_destination_path(&file.folder_root, &expanded);
            if raw_target.extension().and_then(|e| e.to_str()) != Some("zip") {
                let name = raw_target
                    .file_name()
                    .map(|s| format!("{}.zip", s.to_string_lossy()))
                    .unwrap_or_else(|| format!("{}.zip", file.name));
                raw_target.set_file_name(sanitize_filename_segment(&name));
            }

            if is_same_or_descendant(source, &raw_target) {
                return (
                    make_entry(
                        "archiveZip",
                        Some(&raw_target),
                        "skipped",
                        "Cannot archive a folder into itself".into(),
                        false,
                    ),
                    None,
                    touched,
                );
            }

            let resolved = match resolve_conflict(source, &raw_target, *conflict_policy) {
                Ok(Some(p)) => p,
                Ok(None) => {
                    return (
                        make_entry(
                            "archiveZip",
                            Some(&raw_target),
                            "skipped",
                            "Skipped existing archive at destination".into(),
                            false,
                        ),
                        None,
                        touched,
                    );
                }
                Err(e) => {
                    return (make_entry("archiveZip", None, "error", e, false), None, touched);
                }
            };

            if is_same_or_descendant(source, &resolved) {
                return (
                    make_entry(
                        "archiveZip",
                        Some(&resolved),
                        "skipped",
                        "Cannot archive a folder into itself".into(),
                        false,
                    ),
                    None,
                    touched,
                );
            }

            if let Some(parent) = resolved.parent() {
                if let Err(e) = fs::create_dir_all(parent) {
                    return (
                        make_entry(
                            "archiveZip",
                            Some(&resolved),
                            "error",
                            format!("Failed to create archive folder: {}", e),
                            false,
                        ),
                        None,
                        touched,
                    );
                }
            }

            match create_zip_archive(source, &resolved) {
                Ok(()) => {
                    touched.push(resolved.clone());
                    if *delete_original {
                        if let Err(e) = trash::delete(source) {
                            return (
                                make_entry(
                                    "archiveZip",
                                    Some(&resolved),
                                    "error",
                                    format!("Created ZIP, but failed to trash original: {}", e),
                                    false,
                                ),
                                None,
                                touched,
                            );
                        }
                        touched.push(source.clone());
                    }
                    let msg = if *delete_original {
                        format!("Archived to '{}' and moved original to Recycle Bin", resolved.display())
                    } else {
                        format!("Archived to '{}'", resolved.display())
                    };
                    let next = if *delete_original {
                        Some(resolved.clone())
                    } else {
                        None
                    };
                    (
                        make_entry("archiveZip", Some(&resolved), "success", msg, false),
                        next,
                        touched,
                    )
                }
                Err(e) => (
                    make_entry("archiveZip", Some(&resolved), "error", e, false),
                    None,
                    touched,
                ),
            }
        }
        Action::RunCommand {
            command,
            args,
            working_dir,
            ..
        } => {
            if command.trim().is_empty() {
                return (
                    make_entry("runCommand", None, "error", "Command is empty".into(), false),
                    None,
                    touched,
                );
            }
            let filled_args = substitute_command_vars(args, file);
            let arg_list = split_shell_args(&filled_args);
            let mut cmd = Command::new(command.trim());
            cmd.args(&arg_list);
            if !working_dir.trim().is_empty() {
                cmd.current_dir(working_dir.trim());
            } else if let Some(parent) = source.parent() {
                cmd.current_dir(parent);
            }
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }

            match cmd.output() {
                Ok(out) if out.status.success() => (
                    make_entry(
                        "runCommand",
                        None,
                        "success",
                        format!("Executed '{}'", command),
                        false,
                    ),
                    None,
                    touched,
                ),
                Ok(out) => {
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    (
                        make_entry(
                            "runCommand",
                            None,
                            "error",
                            format!("Command exited {:?}: {}", out.status.code(), stderr.trim()),
                            false,
                        ),
                        None,
                        touched,
                    )
                }
                Err(e) => (
                    make_entry(
                        "runCommand",
                        None,
                        "error",
                        format!("Failed to start '{}': {}", command, e),
                        false,
                    ),
                    None,
                    touched,
                ),
            }
        }
        Action::ContinueMatching { .. } => (
            make_entry("continueMatching", None, "success", "Continued matching".into(), false),
            None,
            touched,
        ),
    }
}

fn run_move_like<F>(
    action_type: &str,
    source: &Path,
    raw_target: &Path,
    conflict_policy: ConflictPolicy,
    make_entry: &F,
    touched: &mut Vec<PathBuf>,
) -> (ActivityEntry, Option<PathBuf>, Vec<PathBuf>)
where
    F: Fn(&str, Option<&Path>, &str, String, bool) -> ActivityEntry,
{
    if is_same_or_descendant(source, raw_target) {
        let msg = if paths_equal(source, raw_target) {
            "Already at destination path"
        } else {
            "Cannot move a folder into itself"
        };
        return (
            make_entry(
                action_type,
                Some(raw_target),
                "skipped",
                msg.into(),
                false,
            ),
            None,
            touched.clone(),
        );
    }

    let resolved = match resolve_conflict(source, raw_target, conflict_policy) {
        Ok(Some(p)) => p,
        Ok(None) => {
            return (
                make_entry(
                    action_type,
                    Some(raw_target),
                    "skipped",
                    "Skipped existing file at destination".into(),
                    false,
                ),
                None,
                touched.clone(),
            );
        }
        Err(e) => {
            return (make_entry(action_type, None, "error", e, false), None, touched.clone());
        }
    };

    if is_same_or_descendant(source, &resolved) {
        return (
            make_entry(
                action_type,
                Some(&resolved),
                "skipped",
                "Cannot move a folder into itself".into(),
                false,
            ),
            None,
            touched.clone(),
        );
    }

    if let Some(parent) = resolved.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            return (
                make_entry(
                    action_type,
                    Some(&resolved),
                    "error",
                    format!("Failed to create destination directory: {}", e),
                    false,
                ),
                None,
                touched.clone(),
            );
        }
    }

    match move_path(source, &resolved) {
        Ok(()) => {
            touched.push(source.to_path_buf());
            touched.push(resolved.clone());
            (
                make_entry(
                    action_type,
                    Some(&resolved),
                    "success",
                    format!("Moved to '{}'", resolved.display()),
                    true,
                ),
                Some(resolved),
                touched.clone(),
            )
        }
        Err(e) => (
            make_entry(action_type, Some(&resolved), "error", e, false),
            None,
            touched.clone(),
        ),
    }
}

pub fn move_path(source: &Path, target: &Path) -> Result<(), String> {
    if is_same_or_descendant(source, target) {
        return Err("Cannot move a folder into itself".to_string());
    }
    match fs::rename(source, target) {
        Ok(()) => return Ok(()),
        Err(err) => {
            // Only fall back to copy+remove on genuine cross-device moves
            // (Windows ERROR_NOT_SAME_DEVICE = 17, Unix EXDEV = 18).
            let is_cross_device = matches!(err.raw_os_error(), Some(17) | Some(18));
            if !is_cross_device {
                return Err(format!(
                    "Failed to move '{}' to '{}': {}",
                    source.display(),
                    target.display(),
                    err
                ));
            }
        }
    }
    // Cross-volume fallback: copy then remove
    if source.is_dir() {
        copy_dir_all(source, target)
            .map_err(|e| format!("Failed cross-drive directory copy: {}", e))?;
        fs::remove_dir_all(source)
            .map_err(|e| format!("Copied directory, failed to remove source: {}", e))?;
    } else {
        fs::copy(source, target)
            .map_err(|e| format!("Failed cross-drive file copy: {}", e))?;
        fs::remove_file(source)
            .map_err(|e| format!("Copied file, failed to remove source: {}", e))?;
    }
    Ok(())
}

fn copy_dir_all(src: &Path, dst: &Path) -> io::Result<()> {
    if is_same_or_descendant(src, dst) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Cannot copy a directory into itself",
        ));
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let entry_path = entry.path();
        if paths_equal(&entry_path, dst) {
            continue;
        }
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&entry_path, &dst_path)?;
        } else {
            fs::copy(&entry_path, &dst_path)?;
        }
    }
    Ok(())
}

fn preview_conflict_path(
    source: &Path,
    target: &Path,
    policy: ConflictPolicy,
) -> Option<PathBuf> {
    if paths_equal(source, target) {
        return Some(target.to_path_buf());
    }
    if !target.exists() {
        return Some(target.to_path_buf());
    }
    match policy {
        ConflictPolicy::AutoRename => Some(unique_path(target)),
        ConflictPolicy::Skip => None,
        ConflictPolicy::Overwrite => Some(target.to_path_buf()),
    }
}

fn resolve_conflict(
    source: &Path,
    target: &Path,
    policy: ConflictPolicy,
) -> Result<Option<PathBuf>, String> {
    if !target.exists() || paths_equal(source, target) {
        return Ok(Some(target.to_path_buf()));
    }
    match policy {
        ConflictPolicy::AutoRename => Ok(Some(unique_path(target))),
        ConflictPolicy::Skip => Ok(None),
        ConflictPolicy::Overwrite => {
            if target.is_dir() {
                fs::remove_dir_all(target)
                    .map_err(|e| format!("Failed to overwrite folder '{}': {}", target.display(), e))?;
            } else {
                fs::remove_file(target)
                    .map_err(|e| format!("Failed to overwrite file '{}': {}", target.display(), e))?;
            }
            Ok(Some(target.to_path_buf()))
        }
    }
}

pub fn unique_path(target: &Path) -> PathBuf {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let stem = target
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".to_string());
    let ext = target
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();

    for idx in 1..10_000 {
        let candidate = parent.join(format!("{} ({}){}", stem, idx, ext));
        if !candidate.exists() {
            return candidate;
        }
    }
    parent.join(format!("{}-{}{}", stem, Uuid::new_v4(), ext))
}

fn normalize_cmp_path(p: &Path) -> String {
    p.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}

pub fn paths_equal(a: &Path, b: &Path) -> bool {
    normalize_cmp_path(a) == normalize_cmp_path(b)
}

pub fn is_same_or_descendant(source: &Path, target: &Path) -> bool {
    let s = normalize_cmp_path(source);
    let t = normalize_cmp_path(target);
    if s.is_empty() || t.is_empty() {
        return false;
    }
    t == s || t.starts_with(&format!("{}\\", s))
}

fn create_zip_archive(source: &Path, zip_path: &Path) -> Result<(), String> {
    let out_file = File::create(zip_path)
        .map_err(|e| format!("Failed to create zip '{}': {}", zip_path.display(), e))?;
    let mut writer = zip::ZipWriter::new(out_file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    if source.is_file() {
        let name = source
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "file".to_string());
        writer
            .start_file(name, options)
            .map_err(|e| format!("Zip write error: {}", e))?;
        let mut src = File::open(source)
            .map_err(|e| format!("Failed to read '{}' for zip: {}", source.display(), e))?;
        io::copy(&mut src, &mut writer).map_err(|e| format!("Zip copy error: {}", e))?;
    } else if source.is_dir() {
        let base_name = source
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "folder".to_string());
        for entry in WalkDir::new(source) {
            let entry = entry.map_err(|e| format!("WalkDir error: {}", e))?;
            let path = entry.path();
            let rel = path
                .strip_prefix(source)
                .map_err(|e| format!("Strip prefix error: {}", e))?;
            let zip_name = if rel.as_os_str().is_empty() {
                base_name.clone()
            } else {
                format!("{}/{}", base_name, rel.to_string_lossy().replace('\\', "/"))
            };
            if path.is_dir() {
                writer
                    .add_directory(format!("{}/", zip_name.trim_end_matches('/')), options)
                    .map_err(|e| format!("Zip dir error: {}", e))?;
            } else {
                writer
                    .start_file(zip_name, options)
                    .map_err(|e| format!("Zip file error: {}", e))?;
                let mut f = File::open(path)
                    .map_err(|e| format!("Failed to read '{}': {}", path.display(), e))?;
                io::copy(&mut f, &mut writer).map_err(|e| format!("Zip copy error: {}", e))?;
            }
        }
    }

    writer.finish().map_err(|e| format!("Failed to finalize zip: {}", e))?;
    Ok(())
}

fn substitute_command_vars(raw: &str, file: &FileInfo) -> String {
    let folder_str = file.folder_root.to_string_lossy();
    let file_str = file.path.to_string_lossy();
    raw.replace("{file}", &file_str)
        .replace("{folder}", &folder_str)
        .replace("{name}", &file.name)
        .replace("{ext}", &file.extension)
        .replace("{fullname}", &file.full_name)
}

fn split_shell_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in raw.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use tempfile::tempdir;

    use crate::models::{
        ConditionField, ConditionNode, ConditionOperator, ConditionValue, FileKind, MatchMode,
    };

    fn make_pdf_rule(
        id: &str,
        name: &str,
        actions: Vec<Action>,
    ) -> Rule {
        Rule {
            id: id.into(),
            name: name.into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![ConditionNode::Condition {
                id: "c1".into(),
                field: ConditionField::Kind,
                operator: ConditionOperator::Is,
                value: ConditionValue {
                    kind: Some(FileKind::Document),
                    ..Default::default()
                },
                case_sensitive: false,
            }],
            actions,
        }
    }

    #[test]
    fn preview_and_execute_sort_rename_and_continue_matching() {
        let dir = tempdir().unwrap();
        let watch_dir = dir.path().join("Downloads");
        fs::create_dir_all(&watch_dir).unwrap();
        let file_path = watch_dir.join("report.pdf");
        fs::write(&file_path, b"Quarterly results").unwrap();

        let store = Storage::open_in_dir(dir.path().join("data")).unwrap();

        let folder = WatchedFolder {
            id: "f1".into(),
            name: "Downloads".into(),
            path: watch_dir.to_string_lossy().to_string(),
            enabled: true,
            recursive: false,
            max_depth: 1,
            rules: vec![
                make_pdf_rule(
                    "r1",
                    "Rename & Continue",
                    vec![
                        Action::Rename {
                            id: "a1".into(),
                            pattern: "clean_{name}.{ext}".into(),
                            conflict_policy: ConflictPolicy::AutoRename,
                        },
                        Action::ContinueMatching { id: "a2".into() },
                    ],
                ),
                make_pdf_rule(
                    "r2",
                    "Sort into PDFs",
                    vec![Action::SortIntoSubfolder {
                        id: "a3".into(),
                        pattern: "PDFs".into(),
                        conflict_policy: ConflictPolicy::AutoRename,
                    }],
                ),
            ],
        };

        let info = FileInfo::from_path(&file_path, &watch_dir, None).unwrap();
        let settings = AppSettings::default();

        // Dry-run preview matches actual execution destination
        let preview = evaluate_folder_rules_for_file(&info, &folder.rules, &settings);
        assert!(preview.matched);
        assert_eq!(preview.matched_rule_names, vec!["Rename & Continue", "Sort into PDFs"]);
        let expected_final = watch_dir.join("PDFs").join("clean_report.pdf");
        assert_eq!(
            preview.final_target_path.as_deref(),
            Some(expected_final.to_string_lossy().as_ref())
        );

        let (entries, _) = execute_rules_for_file(&info, &folder, &settings, &store);
        assert_eq!(entries.len(), 2);
        assert!(expected_final.exists());
        assert!(!file_path.exists());
    }

    #[test]
    fn move_conflict_policies_and_archive_zip() {
        let dir = tempdir().unwrap();
        let watch_dir = dir.path().join("Inbox");
        let dest_dir = dir.path().join("Out");
        fs::create_dir_all(&watch_dir).unwrap();
        fs::create_dir_all(&dest_dir).unwrap();

        let existing = dest_dir.join("doc.txt");
        fs::write(&existing, b"old").unwrap();

        let src = watch_dir.join("doc.txt");
        fs::write(&src, b"new content").unwrap();

        let store = Storage::open_in_dir(dir.path().join("db")).unwrap();
        let folder = WatchedFolder {
            id: "f1".into(),
            name: "Inbox".into(),
            path: watch_dir.to_string_lossy().to_string(),
            enabled: true,
            recursive: false,
            max_depth: 1,
            rules: vec![make_pdf_rule(
                "r1",
                "Zip & Move",
                vec![
                    Action::ArchiveZip {
                        id: "z1".into(),
                        destination_pattern: "Archives/{name}.zip".into(),
                        delete_original: false,
                        conflict_policy: ConflictPolicy::AutoRename,
                    },
                    Action::Move {
                        id: "m1".into(),
                        destination: dest_dir.to_string_lossy().to_string(),
                        conflict_policy: ConflictPolicy::AutoRename,
                    },
                ],
            )],
        };

        let info = FileInfo::from_path(&src, &watch_dir, None).unwrap();
        let (entries, _) = execute_rules_for_file(&info, &folder, &AppSettings::default(), &store);
        assert_eq!(entries.len(), 2);

        let zip_path = watch_dir.join("Archives").join("doc.zip");
        assert!(zip_path.exists());
        let mut archive = zip::ZipArchive::new(File::open(&zip_path).unwrap()).unwrap();
        assert_eq!(archive.len(), 1);
        let mut zipped = String::new();
        archive.by_index(0).unwrap().read_to_string(&mut zipped).unwrap();
        assert_eq!(zipped, "new content");

        // Conflict policy AutoRename produced doc (1).txt
        assert!(dest_dir.join("doc (1).txt").exists());
    }

    #[test]
    fn ignores_crdownload_partial_files() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("installer.exe.crdownload");
        fs::write(&p, b"partial").unwrap();
        let info = FileInfo::from_path(&p, dir.path(), None).unwrap();
        let preview = evaluate_folder_rules_for_file(&info, &[], &AppSettings::default());
        assert!(preview.ignored_reason.is_some());
    }

    #[test]
    fn refuses_moving_folder_into_itself_even_when_folder_kind_targeted() {
        let dir = tempdir().unwrap();
        let watch_dir = dir.path().join("Downloads");
        let invoices_dir = watch_dir.join("Invoices");
        fs::create_dir_all(&invoices_dir).unwrap();
        fs::write(invoices_dir.join("sample.pdf"), b"pdf").unwrap();

        let store = Storage::open_in_dir(dir.path().join("db")).unwrap();
        let folder = WatchedFolder {
            id: "f1".into(),
            name: "Downloads".into(),
            path: watch_dir.to_string_lossy().to_string(),
            enabled: true,
            recursive: false,
            max_depth: 1,
            rules: vec![Rule {
                id: "r1".into(),
                name: "Sort Invoices Folder".into(),
                enabled: true,
                color: None,
                match_mode: MatchMode::All,
                conditions: vec![
                    ConditionNode::Condition {
                        id: "c1".into(),
                        field: ConditionField::Kind,
                        operator: ConditionOperator::Is,
                        value: ConditionValue {
                            kind: Some(FileKind::Folder),
                            ..Default::default()
                        },
                        case_sensitive: false,
                    },
                    ConditionNode::Condition {
                        id: "c2".into(),
                        field: ConditionField::Name,
                        operator: ConditionOperator::Contains,
                        value: ConditionValue {
                            text: Some("invoice".into()),
                            ..Default::default()
                        },
                        case_sensitive: false,
                    },
                ],
                actions: vec![Action::SortIntoSubfolder {
                    id: "a1".into(),
                    pattern: "Invoices".into(),
                    conflict_policy: ConflictPolicy::AutoRename,
                }],
            }],
        };

        let info = FileInfo::from_path(&invoices_dir, &watch_dir, None).unwrap();
        let (entries, _) = execute_rules_for_file(&info, &folder, &AppSettings::default(), &store);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].status, "skipped");
        assert!(!invoices_dir.join("Invoices").exists());
        assert!(move_path(&invoices_dir, &invoices_dir.join("Invoices")).is_err());
    }
}
