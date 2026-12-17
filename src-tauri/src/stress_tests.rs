use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Instant;

use tempfile::tempdir;

use crate::engine::evaluator::evaluate_rule_conditions;
use crate::engine::executor::evaluate_folder_rules_for_file;
use crate::engine::file_info::FileInfo;
use crate::models::{
    Action, AppSettings, ConditionField, ConditionNode, ConditionOperator, ConditionValue,
    ConflictPolicy, FileKind, MatchMode, Rule, SizeUnit, WatchedFolder,
};
use crate::nl_parser::parse_plain_english;
use crate::storage::Storage;
use crate::watcher::run_folder_pass;

fn leaf(
    id: &str,
    field: ConditionField,
    operator: ConditionOperator,
    value: ConditionValue,
) -> ConditionNode {
    ConditionNode::Condition {
        id: id.into(),
        field,
        operator,
        value,
        case_sensitive: false,
    }
}

#[test]
fn stress_1000_files_multi_rule_throughput() {
    let dir = tempdir().unwrap();
    let watch_dir = dir.path().join("Watch");
    fs::create_dir_all(&watch_dir).unwrap();
    let store = Storage::open_in_dir(dir.path().join("db")).unwrap();

    // Create 10 existing subdirectories (including target folder names) to confirm folders are never touched
    for d in ["Invoices", "Media", "Archives", "Logs", "Other", "Temp1", "Temp2", "Temp3", "Temp4", "Temp5"] {
        fs::create_dir_all(watch_dir.join(d)).unwrap();
    }

    // Create 1,000 real files across diverse categories
    // - 200 PDF invoices matching regex `invoice_(\d{4})_(\d+)`
    // - 200 images (100 png, 100 jpg)
    // - 200 Vietnamese/Unicode mp4 videos
    // - 150 text logs containing "ERROR_CODE"
    // - 100 zip archives
    // - 100 miscellaneous .dat files
    // - 50 partial .crdownload files (must be ignored!)
    for i in 0..200 {
        fs::write(watch_dir.join(format!("invoice_2026_{:03}.pdf", i)), b"PDF invoice").unwrap();
    }
    for i in 0..100 {
        fs::write(watch_dir.join(format!("photo_{:03}.png", i)), b"PNG").unwrap();
        fs::write(watch_dir.join(format!("shot_{:03}.jpg", i)), b"JPG").unwrap();
    }
    for i in 0..200 {
        fs::write(
            watch_dir.join(format!("Bài Giảng Tiếng Việt {:03}.mp4", i)),
            b"MP4",
        )
        .unwrap();
    }
    for i in 0..150 {
        let mut f = File::create(watch_dir.join(format!("app_{:03}.log", i))).unwrap();
        writeln!(f, "2026-12-11 INFO startup\nERROR_CODE=503 retry").unwrap();
    }
    for i in 0..100 {
        fs::write(watch_dir.join(format!("bundle_{:03}.txt", i)), vec![b'x'; 2048]).unwrap();
    }
    for i in 0..100 {
        fs::write(watch_dir.join(format!("misc_{:03}.dat", i)), b"raw").unwrap();
    }
    for i in 0..50 {
        fs::write(watch_dir.join(format!("downloading_{:02}.exe.crdownload", i)), b"part").unwrap();
    }

    let rules = vec![
        Rule {
            id: "r1".into(),
            name: "Regex Invoice Rename + Sort".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![
                leaf(
                    "c1",
                    ConditionField::Extension,
                    ConditionOperator::Is,
                    ConditionValue {
                        text: Some("pdf".into()),
                        ..Default::default()
                    },
                ),
                leaf(
                    "c2",
                    ConditionField::Name,
                    ConditionOperator::MatchesRegex,
                    ConditionValue {
                        text: Some(r"invoice_(\d{4})_(\d+)".into()),
                        ..Default::default()
                    },
                ),
            ],
            actions: vec![
                Action::Rename {
                    id: "a1".into(),
                    pattern: "{match:1}-{match:2}.{ext}".into(),
                    conflict_policy: ConflictPolicy::AutoRename,
                },
                Action::SortIntoSubfolder {
                    id: "a2".into(),
                    pattern: "Invoices/{match:1}".into(),
                    conflict_policy: ConflictPolicy::AutoRename,
                },
            ],
        },
        Rule {
            id: "r2".into(),
            name: "Sort Images".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::Any,
            conditions: vec![ConditionNode::Group {
                id: "g1".into(),
                match_mode: MatchMode::Any,
                children: vec![
                    leaf(
                        "c3",
                        ConditionField::Extension,
                        ConditionOperator::Is,
                        ConditionValue {
                            text: Some("png".into()),
                            ..Default::default()
                        },
                    ),
                    leaf(
                        "c4",
                        ConditionField::Extension,
                        ConditionOperator::Is,
                        ConditionValue {
                            text: Some("jpg".into()),
                            ..Default::default()
                        },
                    ),
                ],
            }],
            actions: vec![Action::SortIntoSubfolder {
                id: "a3".into(),
                pattern: "Media/Images".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        },
        Rule {
            id: "r3".into(),
            name: "Unicode Videos".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![
                leaf(
                    "c5",
                    ConditionField::Kind,
                    ConditionOperator::Is,
                    ConditionValue {
                        kind: Some(FileKind::Video),
                        ..Default::default()
                    },
                ),
                leaf(
                    "c6",
                    ConditionField::Name,
                    ConditionOperator::Contains,
                    ConditionValue {
                        text: Some("tiếng việt".into()),
                        ..Default::default()
                    },
                ),
            ],
            actions: vec![Action::SortIntoSubfolder {
                id: "a4".into(),
                pattern: "Media/Videos".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        },
        Rule {
            id: "r4".into(),
            name: "Logs with ERROR_CODE".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![
                leaf(
                    "c7",
                    ConditionField::Extension,
                    ConditionOperator::Is,
                    ConditionValue {
                        text: Some("log".into()),
                        ..Default::default()
                    },
                ),
                leaf(
                    "c8",
                    ConditionField::Contents,
                    ConditionOperator::Contains,
                    ConditionValue {
                        text: Some("ERROR_CODE".into()),
                        ..Default::default()
                    },
                ),
            ],
            actions: vec![Action::SortIntoSubfolder {
                id: "a5".into(),
                pattern: "Logs".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        },
        Rule {
            id: "r5".into(),
            name: "Size-based Bundle Sort".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![
                leaf(
                    "c9",
                    ConditionField::Extension,
                    ConditionOperator::Is,
                    ConditionValue {
                        text: Some("txt".into()),
                        ..Default::default()
                    },
                ),
                leaf(
                    "c10",
                    ConditionField::Size,
                    ConditionOperator::GreaterThan,
                    ConditionValue {
                        number: Some(1.0),
                        size_unit: Some(SizeUnit::Kb),
                        ..Default::default()
                    },
                ),
            ],
            actions: vec![Action::ArchiveZip {
                id: "a6".into(),
                destination_pattern: "Archives/{name}.zip".into(),
                delete_original: false,
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        },
        Rule {
            id: "r6".into(),
            name: "Exclude None Rule".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::None,
            conditions: vec![leaf(
                "c11",
                ConditionField::Extension,
                ConditionOperator::Is,
                ConditionValue {
                    text: Some("dat".into()),
                    ..Default::default()
                },
            )],
            actions: vec![Action::ContinueMatching { id: "a7".into() }],
        },
        Rule {
            id: "r7".into(),
            name: "Remaining DAT".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![leaf(
                "c12",
                ConditionField::Extension,
                ConditionOperator::Is,
                ConditionValue {
                    text: Some("dat".into()),
                    ..Default::default()
                },
            )],
            actions: vec![Action::SortIntoSubfolder {
                id: "a8".into(),
                pattern: "Other".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        },
    ];

    let folder = WatchedFolder {
        id: "stress-folder".into(),
        name: "Watch".into(),
        path: watch_dir.to_string_lossy().to_string(),
        enabled: true,
        recursive: false,
        max_depth: 1,
        rules,
    };

    let t0 = Instant::now();
    let summary = run_folder_pass(&folder, &AppSettings::default(), &store, None);
    let elapsed = t0.elapsed();
    println!(
        "[STRESS 1000] scanned={} matched={} actions={} errors={} elapsed={:?}",
        summary.files_scanned,
        summary.files_matched,
        summary.actions_executed,
        summary.errors,
        elapsed
    );

    assert_eq!(summary.errors, 0);
    assert_eq!(summary.files_scanned, 1010); // 1000 files + 10 directories
    assert_eq!(summary.files_matched, 950); // 1000 - 50 crdownload; 100 .txt + 100 .dat + 200 pdf + 200 img + 200 mp4 + 150 log
    assert!(watch_dir.join("Invoices").join("2026").join("2026-000.pdf").exists());
    assert!(watch_dir.join("Media").join("Images").join("photo_000.png").exists());
    assert!(watch_dir.join("Media").join("Videos").join("Bài Giảng Tiếng Việt 000.mp4").exists());
    assert!(watch_dir.join("Logs").join("app_000.log").exists());
    assert!(watch_dir.join("Archives").join("bundle_000.zip").exists());
    assert!(watch_dir.join("Other").join("misc_000.dat").exists());
    assert!(watch_dir.join("downloading_00.exe.crdownload").exists());
    // Target directories themselves stayed intact
    assert!(watch_dir.join("Invoices").is_dir());
    assert!(watch_dir.join("Logs").is_dir());
    assert!(elapsed.as_secs_f64() < 15.0, "Stress test took too long: {:?}", elapsed);
}

#[test]
fn stress_concurrent_sqlite_and_50_move_undo_roundtrips() {
    let dir = tempdir().unwrap();
    let watch_dir = dir.path().join("Inbox");
    fs::create_dir_all(&watch_dir).unwrap();
    let store = Arc::new(Storage::open_in_dir(dir.path().join("db")).unwrap());

    for i in 0..50 {
        fs::write(watch_dir.join(format!("doc_{:02}.txt", i)), b"undo me").unwrap();
    }

    let folder = WatchedFolder {
        id: "f-undo".into(),
        name: "Inbox".into(),
        path: watch_dir.to_string_lossy().to_string(),
        enabled: true,
        recursive: false,
        max_depth: 1,
        rules: vec![Rule {
            id: "r1".into(),
            name: "Move Docs".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![leaf(
                "c1",
                ConditionField::Extension,
                ConditionOperator::Is,
                ConditionValue {
                    text: Some("txt".into()),
                    ..Default::default()
                },
            )],
            actions: vec![Action::SortIntoSubfolder {
                id: "a1".into(),
                pattern: "Processed".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        }],
    };

    let summary = run_folder_pass(&folder, &AppSettings::default(), &store, None);
    assert_eq!(summary.actions_executed, 50);
    assert_eq!(summary.errors, 0);

    // Hammer SQLite concurrently from 6 reader/writer threads while undoing all 50 moves
    let mut handles = Vec::new();
    for t in 0..6 {
        let s = Arc::clone(&store);
        let wd = watch_dir.clone();
        handles.push(thread::spawn(move || {
            for i in 0..20 {
                let paths = vec![wd.join(format!("thread_{}_{}.txt", t, i))];
                let map = s.get_or_record_added_at_batch("f-concurrent", &paths);
                assert_eq!(map.len(), 1);
                let list = s.list_activity(50).unwrap();
                assert!(!list.is_empty());
                let _ = s.get_added_at_readonly("f-concurrent", &paths[0]);
            }
        }));
    }

    for entry in &summary.entries {
        let reverted = store.undo_activity(&entry.id).unwrap();
        assert_eq!(reverted.status, "undone");
        // Re-undoing must fail cleanly
        assert!(store.undo_activity(&entry.id).is_err());
    }

    for h in handles {
        h.join().unwrap();
    }

    for i in 0..50 {
        assert!(watch_dir.join(format!("doc_{:02}.txt", i)).exists());
        assert!(!watch_dir.join("Processed").join(format!("doc_{:02}.txt", i)).exists());
    }
}

#[test]
fn stress_adversarial_edge_cases() {
    let dir = tempdir().unwrap();
    let watch_dir = dir.path().join("Edge");
    let sub_dir = watch_dir.join("MyFolder");
    fs::create_dir_all(&sub_dir).unwrap();

    // 1. 10-level deeply nested condition tree
    let mut node = leaf(
        "leaf",
        ConditionField::Extension,
        ConditionOperator::Is,
        ConditionValue {
            text: Some("txt".into()),
            ..Default::default()
        },
    );
    for depth in 0..10 {
        node = ConditionNode::Group {
            id: format!("g-{}", depth),
            match_mode: MatchMode::All,
            children: vec![node],
        };
    }

    let sample = watch_dir.join("test.txt");
    fs::write(&sample, b"hello").unwrap();
    let info = FileInfo::from_path(&sample, &watch_dir, None).unwrap();
    let settings = AppSettings::default();
    assert!(evaluate_rule_conditions(MatchMode::All, &[node], &info, &settings).matched);

    // 2. Invalid regex never panics and returns matched=false
    let bad_regex = leaf(
        "bad-re",
        ConditionField::Name,
        ConditionOperator::MatchesRegex,
        ConditionValue {
            text: Some("([unclosed".into()),
            ..Default::default()
        },
    );
    assert!(!evaluate_rule_conditions(MatchMode::All, &[bad_regex], &info, &settings).matched);

    // 3. Large file > max_content_scan_bytes (5 MB) skips Contents safely
    let big_file = watch_dir.join("big.log");
    fs::write(&big_file, vec![b'A'; 6 * 1024 * 1024]).unwrap();
    let big_info = FileInfo::from_path(&big_file, &watch_dir, None).unwrap();
    let content_cond = leaf(
        "big-c",
        ConditionField::Contents,
        ConditionOperator::Contains,
        ConditionValue {
            text: Some("A".into()),
            ..Default::default()
        },
    );
    assert!(!evaluate_rule_conditions(MatchMode::All, &[content_cond], &big_info, &settings).matched);

    // 4. Traversal & illegal Windows chars in SortIntoSubfolder and Rename stay inside watch_dir
    let store = Storage::open_in_dir(dir.path().join("db")).unwrap();
    let folder = WatchedFolder {
        id: "edge".into(),
        name: "Edge".into(),
        path: watch_dir.to_string_lossy().to_string(),
        enabled: true,
        recursive: false,
        max_depth: 1,
        rules: vec![Rule {
            id: "r-sanitize".into(),
            name: "Sanitize".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![leaf(
                "c1",
                ConditionField::Extension,
                ConditionOperator::Is,
                ConditionValue {
                    text: Some("txt".into()),
                    ..Default::default()
                },
            )],
            actions: vec![
                Action::Rename {
                    id: "a1".into(),
                    pattern: "bad:name*?.txt".into(),
                    conflict_policy: ConflictPolicy::AutoRename,
                },
                Action::SortIntoSubfolder {
                    id: "a2".into(),
                    pattern: "../../Windows/System32/Safe:Sub".into(),
                    conflict_policy: ConflictPolicy::AutoRename,
                },
            ],
        }],
    };
    let summary = run_folder_pass(&folder, &settings, &store, None);
    assert_eq!(summary.errors, 0);
    assert!(watch_dir
        .join("Windows")
        .join("System32")
        .join("Safe_Sub")
        .join("bad_name__.txt")
        .exists());

    // 5. Self-nested ArchiveZip on a directory is skipped safely
    let zip_self_folder = WatchedFolder {
        id: "zip-edge".into(),
        name: "Edge".into(),
        path: watch_dir.to_string_lossy().to_string(),
        enabled: true,
        recursive: false,
        max_depth: 1,
        rules: vec![Rule {
            id: "r-zip".into(),
            name: "Zip Self".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![leaf(
                "k1",
                ConditionField::Kind,
                ConditionOperator::Is,
                ConditionValue {
                    kind: Some(FileKind::Folder),
                    ..Default::default()
                },
            )],
            actions: vec![Action::ArchiveZip {
                id: "z1".into(),
                destination_pattern: "MyFolder/nested.zip".into(),
                delete_original: false,
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        }],
    };
    let sub_info = FileInfo::from_path(&sub_dir, &watch_dir, None).unwrap();
    let preview = evaluate_folder_rules_for_file(&sub_info, &zip_self_folder.rules, &settings);
    assert!(preview.rule_results[0].planned_actions[0].warning.is_some());
    assert!(!sub_dir.join("nested.zip").exists());

    // 6. Empty / garbage prompts to NL parser never panic
    assert!(parse_plain_english("", None, None).rules.is_empty());
    assert_eq!(parse_plain_english("??? !!! ???", None, None).rules.len(), 1);
}

#[test]
fn stress_dry_run_vs_execute_parity_100_files() {
    let dir = tempdir().unwrap();
    let watch_dir = dir.path().join("Parity");
    fs::create_dir_all(&watch_dir).unwrap();
    let store = Storage::open_in_dir(dir.path().join("db")).unwrap();

    for i in 0..100 {
        let ext = match i % 4 {
            0 => "pdf",
            1 => "png",
            2 => "txt",
            _ => "bin",
        };
        fs::write(watch_dir.join(format!("item_{:03}.{}", i, ext)), b"data").unwrap();
    }

    let rules = vec![
        Rule {
            id: "p1".into(),
            name: "PDFs".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![leaf(
                "c1",
                ConditionField::Extension,
                ConditionOperator::Is,
                ConditionValue {
                    text: Some("pdf".into()),
                    ..Default::default()
                },
            )],
            actions: vec![
                Action::Rename {
                    id: "a1".into(),
                    pattern: "doc_{name}.{ext}".into(),
                    conflict_policy: ConflictPolicy::AutoRename,
                },
                Action::SortIntoSubfolder {
                    id: "a2".into(),
                    pattern: "Docs".into(),
                    conflict_policy: ConflictPolicy::AutoRename,
                },
            ],
        },
        Rule {
            id: "p2".into(),
            name: "Images".into(),
            enabled: true,
            color: None,
            match_mode: MatchMode::All,
            conditions: vec![leaf(
                "c2",
                ConditionField::Kind,
                ConditionOperator::Is,
                ConditionValue {
                    kind: Some(FileKind::Image),
                    ..Default::default()
                },
            )],
            actions: vec![Action::SortIntoSubfolder {
                id: "a3".into(),
                pattern: "Pics".into(),
                conflict_policy: ConflictPolicy::AutoRename,
            }],
        },
    ];

    let settings = AppSettings::default();
    let mut predictions: Vec<(PathBuf, Option<PathBuf>, bool)> = Vec::new();
    for entry in fs::read_dir(&watch_dir).unwrap() {
        let path = entry.unwrap().path();
        let info = FileInfo::from_path(&path, &watch_dir, None).unwrap();
        let prev = evaluate_folder_rules_for_file(&info, &rules, &settings);
        predictions.push((
            path,
            prev.final_target_path.map(PathBuf::from),
            prev.matched,
        ));
    }

    let folder = WatchedFolder {
        id: "parity".into(),
        name: "Parity".into(),
        path: watch_dir.to_string_lossy().to_string(),
        enabled: true,
        recursive: false,
        max_depth: 1,
        rules,
    };

    let summary = run_folder_pass(&folder, &settings, &store, None);
    assert_eq!(summary.errors, 0);
    assert_eq!(summary.files_matched, 50); // 25 pdf + 25 png

    for (src, target_opt, matched) in predictions {
        if matched {
            let target = target_opt.expect("matched rule should predict target");
            assert!(target.exists(), "predicted target missing: {:?}", target);
            assert!(!src.exists(), "source should have moved: {:?}", src);
        } else {
            assert!(src.exists(), "unmatched file should remain untouched: {:?}", src);
        }
    }
}

#[test]
fn soak_dir_scanner_1500_files_and_repeated_scans() {
    use crate::dir_scanner::scan_directory_recommendations;

    let dir = tempdir().unwrap();
    let soak_dir = dir.path().join("SoakFolder");
    fs::create_dir_all(&soak_dir).unwrap();
    let store = Storage::open_in_dir(dir.path().join("db")).unwrap();

    for sub in ["SubA", "SubB", "SubC", "SubD", "SubE"] {
        fs::create_dir_all(soak_dir.join(sub)).unwrap();
    }

    // 1,500+ real files across mixed types + 50 ignored .crdownload files + duplicates
    for i in 0..400 {
        fs::write(soak_dir.join(format!("invoice_2026_{:03}.pdf", i)), format!("PDF {}", i)).unwrap();
    }
    for i in 0..400 {
        fs::write(soak_dir.join(format!("photo_{:03}.png", i)), format!("PNG {}", i)).unwrap();
    }
    for i in 0..300 {
        fs::write(soak_dir.join(format!("archive_{:03}.zip", i)), b"PK\x03\x04zip").unwrap();
    }
    for i in 0..200 {
        fs::write(
            soak_dir.join(format!("Tài liệu Tiếng Việt {:03}.docx", i)),
            format!("DOCX {}", i),
        )
        .unwrap();
    }
    for i in 0..200 {
        fs::write(soak_dir.join(format!("clip_{:03}.mp4", i)), format!("MP4 {}", i)).unwrap();
    }
    for i in 0..50 {
        fs::write(soak_dir.join(format!("partial_{:03}.crdownload", i)), b"tmp").unwrap();
    }

    let settings = AppSettings::default();
    let path_str = soak_dir.to_string_lossy().to_string();

    // 1. Bounded scan on >1,500 files must cap at 1,000, set truncated=true, and stay fast
    let start = Instant::now();
    let res = scan_directory_recommendations(&path_str, false, None, &[], &settings).unwrap();
    let first_elapsed = start.elapsed();
    assert!(res.summary.truncated, "expected truncated=true for >1000 files");
    assert_eq!(res.summary.total_files, 1000);
    assert!(
        !res.recommendations.is_empty(),
        "expected heuristic recommendations on 1500-file folder"
    );
    assert!(
        first_elapsed.as_secs_f64() < 5.0,
        "1500-file bounded scan took too long: {:?}",
        first_elapsed
    );

    // 2. Soak loop: 15 consecutive scans to verify determinism and no resource leaks
    let soak_start = Instant::now();
    for _ in 0..15 {
        let iter_res = scan_directory_recommendations(&path_str, false, None, &[], &settings).unwrap();
        assert_eq!(iter_res.summary.total_files, 1000);
        assert_eq!(iter_res.recommendations.len(), res.recommendations.len());
    }
    let soak_elapsed = soak_start.elapsed();
    assert!(
        soak_elapsed.as_secs_f64() < 15.0,
        "15-iteration soak scan took too long: {:?}",
        soak_elapsed
    );

    // 3. End-to-end execution of recommended rules + zero errors
    let recommended_rules: Vec<Rule> = res.recommendations.into_iter().map(|r| r.rule).collect();
    let folder = WatchedFolder {
        id: "soak".into(),
        name: "SoakFolder".into(),
        path: path_str,
        enabled: true,
        recursive: false,
        max_depth: 1,
        rules: recommended_rules,
    };
    let run_summary = run_folder_pass(&folder, &settings, &store, None);
    assert_eq!(run_summary.errors, 0);
    assert!(run_summary.actions_executed > 0);
    println!(
        "[SOAK] 1500-file bounded scan: {:?} | 15x soak loop: {:?} | executed {} actions with 0 errors",
        first_elapsed, soak_elapsed, run_summary.actions_executed
    );
}
