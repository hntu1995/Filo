use uuid::Uuid;

use crate::models::{
    Action, ConditionField, ConditionNode, ConditionOperator, ConditionValue, ConflictPolicy,
    DurationUnit, FileKind, MatchMode, Rule, RuleTemplate,
};

pub fn builtin_templates() -> Vec<RuleTemplate> {
    vec![
        RuleTemplate {
            id: "tpl-images-year-month".into(),
            title: "Sort Images into Year / Month".into(),
            description: "Organizes photos and graphics into subfolders like 2026/12 based on modified date.".into(),
            category: "Media".into(),
            rule: Rule {
                id: Uuid::new_v4().to_string(),
                name: "Sort Images by Year & Month".into(),
                enabled: true,
                color: Some("indigo".into()),
                match_mode: MatchMode::All,
                conditions: vec![ConditionNode::Condition {
                    id: Uuid::new_v4().to_string(),
                    field: ConditionField::Kind,
                    operator: ConditionOperator::Is,
                    value: ConditionValue {
                        kind: Some(FileKind::Image),
                        ..Default::default()
                    },
                    case_sensitive: false,
                }],
                actions: vec![Action::SortIntoSubfolder {
                    id: Uuid::new_v4().to_string(),
                    pattern: "Images/{date_modified:YYYY}/{date_modified:MM}".into(),
                    conflict_policy: ConflictPolicy::AutoRename,
                }],
            },
        },
        RuleTemplate {
            id: "tpl-documents".into(),
            title: "Organize PDFs & Documents".into(),
            description: "Groups PDFs, Word docs, and spreadsheets into a clean Documents subfolder.".into(),
            category: "Documents".into(),
            rule: Rule {
                id: Uuid::new_v4().to_string(),
                name: "Organize Documents & Sheets".into(),
                enabled: true,
                color: Some("emerald".into()),
                match_mode: MatchMode::Any,
                conditions: vec![
                    ConditionNode::Condition {
                        id: Uuid::new_v4().to_string(),
                        field: ConditionField::Kind,
                        operator: ConditionOperator::Is,
                        value: ConditionValue {
                            kind: Some(FileKind::Document),
                            ..Default::default()
                        },
                        case_sensitive: false,
                    },
                    ConditionNode::Condition {
                        id: Uuid::new_v4().to_string(),
                        field: ConditionField::Kind,
                        operator: ConditionOperator::Is,
                        value: ConditionValue {
                            kind: Some(FileKind::Spreadsheet),
                            ..Default::default()
                        },
                        case_sensitive: false,
                    },
                ],
                actions: vec![Action::SortIntoSubfolder {
                    id: Uuid::new_v4().to_string(),
                    pattern: "Documents".into(),
                    conflict_policy: ConflictPolicy::AutoRename,
                }],
            },
        },
        RuleTemplate {
            id: "tpl-old-installers".into(),
            title: "Recycle Old Installers (7+ Days)".into(),
            description: "Moves .exe and .msi installers older than 7 days to the Windows Recycle Bin.".into(),
            category: "Cleanup".into(),
            rule: Rule {
                id: Uuid::new_v4().to_string(),
                name: "Recycle Old Installers".into(),
                enabled: true,
                color: Some("rose".into()),
                match_mode: MatchMode::All,
                conditions: vec![
                    ConditionNode::Condition {
                        id: Uuid::new_v4().to_string(),
                        field: ConditionField::Kind,
                        operator: ConditionOperator::Is,
                        value: ConditionValue {
                            kind: Some(FileKind::Installer),
                            ..Default::default()
                        },
                        case_sensitive: false,
                    },
                    ConditionNode::Condition {
                        id: Uuid::new_v4().to_string(),
                        field: ConditionField::DateAdded,
                        operator: ConditionOperator::NotInLast,
                        value: ConditionValue {
                            duration_amount: Some(7),
                            duration_unit: Some(DurationUnit::Days),
                            ..Default::default()
                        },
                        case_sensitive: false,
                    },
                ],
                actions: vec![Action::Trash {
                    id: Uuid::new_v4().to_string(),
                }],
            },
        },
        RuleTemplate {
            id: "tpl-screenshots".into(),
            title: "Date-Stamp & File Screenshots".into(),
            description: "Renames screenshots with a YYYY-MM-DD prefix and sorts them into Screenshots/Year.".into(),
            category: "Media".into(),
            rule: Rule {
                id: Uuid::new_v4().to_string(),
                name: "Clean Up Screenshots".into(),
                enabled: true,
                color: Some("violet".into()),
                match_mode: MatchMode::All,
                conditions: vec![
                    ConditionNode::Condition {
                        id: Uuid::new_v4().to_string(),
                        field: ConditionField::Name,
                        operator: ConditionOperator::StartsWith,
                        value: ConditionValue {
                            text: Some("Screenshot".into()),
                            ..Default::default()
                        },
                        case_sensitive: false,
                    },
                    ConditionNode::Condition {
                        id: Uuid::new_v4().to_string(),
                        field: ConditionField::Kind,
                        operator: ConditionOperator::Is,
                        value: ConditionValue {
                            kind: Some(FileKind::Image),
                            ..Default::default()
                        },
                        case_sensitive: false,
                    },
                ],
                actions: vec![
                    Action::Rename {
                        id: Uuid::new_v4().to_string(),
                        pattern: "{date_created:YYYY-MM-DD} - {name}.{ext}".into(),
                        conflict_policy: ConflictPolicy::AutoRename,
                    },
                    Action::SortIntoSubfolder {
                        id: Uuid::new_v4().to_string(),
                        pattern: "Screenshots/{date_created:YYYY}".into(),
                        conflict_policy: ConflictPolicy::AutoRename,
                    },
                ],
            },
        },
    ]
}
