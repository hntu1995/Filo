use std::time::Duration;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::{
    Action, AiModelOption, AiProvider, AiSettings, ConditionNode, GeneratedRulesResult, Rule,
    SampleFilesSummary,
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AiJsonPayload {
    rules: Vec<Rule>,
    #[serde(default)]
    explanation: String,
    #[serde(default)]
    warnings: Vec<String>,
}

const GEMINI_FALLBACK_MODELS: &[&str] = &[
    "gemini-3.5-flash-lite",
    "gemini-3.1-flash-lite",
    "gemini-flash-lite-latest",
    "gemini-3.5-flash",
];

pub fn generate_with_ai(
    prompt: &str,
    folder_name: Option<&str>,
    folder_path: Option<&str>,
    sample_summary: Option<&SampleFilesSummary>,
    ai: &AiSettings,
) -> Result<GeneratedRulesResult, String> {
    if prompt.trim().is_empty() {
        return Err("Prompt cannot be empty".into());
    }

    let system_prompt = build_system_prompt(folder_name, folder_path);
    let user_prompt = build_user_prompt(prompt, sample_summary);
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(35))
        .build();

    let (raw_text, engine_used, fallback_note) = match ai.provider {
        AiProvider::None => {
            return Err("AI provider is disabled in Settings".into());
        }
        AiProvider::Gemini => {
            let api_key = ai.api_key.trim();
            if api_key.is_empty() {
                return Err("Gemini API key is required in Settings".into());
            }
            let gemini_agent = ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(15))
                .build();
            let candidates = gemini_model_candidates(&ai.model);
            let body = serde_json::json!({
                "systemInstruction": {
                    "parts": [{ "text": system_prompt }]
                },
                "contents": [{
                    "role": "user",
                    "parts": [{ "text": user_prompt }]
                }],
                "generationConfig": {
                    "responseMimeType": "application/json",
                    "temperature": 0.1
                }
            });

            let mut last_err: Option<String> = None;
            let mut succeeded: Option<(String, String, Option<String>)> = None;

            for (idx, model) in candidates.iter().enumerate() {
                let url = format!(
                    "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
                    model
                );
                match gemini_agent
                    .post(&url)
                    .set("x-goog-api-key", api_key)
                    .send_json(body.clone())
                {
                    Ok(resp) => {
                        let json: serde_json::Value = resp
                            .into_json()
                            .map_err(|e| format!("Failed to read Gemini response: {}", e))?;
                        let text = json["candidates"][0]["content"]["parts"][0]["text"]
                            .as_str()
                            .ok_or_else(|| "Gemini returned an empty response".to_string())?
                            .to_string();
                        let note = if idx > 0 {
                            Some(format!(
                                "Primary model '{}' was busy/unavailable; automatically used '{}'.",
                                candidates[0], model
                            ))
                        } else {
                            None
                        };
                        succeeded = Some((text, format!("gemini ({})", model), note));
                        break;
                    }
                    Err(err) => {
                        let retryable = is_retryable_gemini_error(&err);
                        let formatted = format_ureq_error("Gemini", err);
                        if !retryable {
                            return Err(formatted);
                        }
                        last_err = Some(formatted);
                    }
                }
            }

            match succeeded {
                Some(ok) => ok,
                None => {
                    return Err(last_err
                        .unwrap_or_else(|| "All Gemini models failed or are overloaded".into()));
                }
            }
        }
        AiProvider::OpenAiCompatible => {
            let api_key = ai.api_key.trim();
            if api_key.is_empty() {
                return Err("API key is required for OpenAI-compatible provider".into());
            }
            let base = if ai.base_url.trim().is_empty() {
                "https://api.openai.com/v1"
            } else {
                ai.base_url.trim().trim_end_matches('/')
            };
            let model = if ai.model.trim().is_empty() {
                "gpt-4o-mini"
            } else {
                ai.model.trim()
            };
            let url = format!("{}/chat/completions", base);

            #[derive(Serialize)]
            struct OpenAiMsg<'a> {
                role: &'a str,
                content: &'a str,
            }

            let body = serde_json::json!({
                "model": model,
                "temperature": 0.1,
                "response_format": { "type": "json_object" },
                "messages": [
                    OpenAiMsg { role: "system", content: &system_prompt },
                    OpenAiMsg { role: "user", content: &user_prompt },
                ]
            });

            let resp = agent
                .post(&url)
                .set("Authorization", &format!("Bearer {}", api_key))
                .send_json(body)
                .map_err(|e| format_ureq_error("OpenAI-compatible", e))?;

            let json: serde_json::Value = resp
                .into_json()
                .map_err(|e| format!("Failed to read OpenAI-compatible response: {}", e))?;

            let text = json["choices"][0]["message"]["content"]
                .as_str()
                .ok_or_else(|| "AI provider returned an empty message".to_string())?
                .to_string();
            (text, "openAiCompatible".to_string(), None)
        }
        AiProvider::Ollama => {
            let base = if ai.base_url.trim().is_empty() {
                "http://localhost:11434"
            } else {
                ai.base_url.trim().trim_end_matches('/')
            };
            let model = if ai.model.trim().is_empty() {
                "llama3.2"
            } else {
                ai.model.trim()
            };
            let url = format!("{}/api/chat", base);
            let body = serde_json::json!({
                "model": model,
                "stream": false,
                "format": "json",
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": &user_prompt }
                ]
            });

            let resp = agent
                .post(&url)
                .send_json(body)
                .map_err(|e| format_ureq_error("Ollama", e))?;

            let json: serde_json::Value = resp
                .into_json()
                .map_err(|e| format!("Failed to read Ollama response: {}", e))?;

            let text = json["message"]["content"]
                .as_str()
                .ok_or_else(|| "Ollama returned an empty message".to_string())?
                .to_string();
            (text, "ollama".to_string(), None)
        }
    };

    let mut result = parse_ai_response_json(&raw_text, &engine_used)?;
    if let Some(note) = fallback_note {
        result.warnings.insert(0, note);
    }
    Ok(result)
}

pub fn gemini_model_candidates(configured: &str) -> Vec<String> {
    let primary = normalize_gemini_model(configured);
    let mut out = vec![primary];
    for fallback in GEMINI_FALLBACK_MODELS {
        if !out.iter().any(|m| m == fallback) {
            out.push((*fallback).to_string());
        }
    }
    out
}

fn is_retryable_gemini_error(err: &ureq::Error) -> bool {
    match err {
        ureq::Error::Status(code, _) => matches!(*code, 404 | 429 | 500 | 502 | 503 | 504),
        ureq::Error::Transport(_) => true,
    }
}

pub fn list_available_models(ai: &AiSettings) -> Result<Vec<AiModelOption>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(12))
        .build();

    match ai.provider {
        AiProvider::None => Ok(Vec::new()),
        AiProvider::Gemini => {
            let api_key = ai.api_key.trim();
            if api_key.is_empty() {
                return Err("Enter your Gemini API key first to load available models.".into());
            }
            let url = "https://generativelanguage.googleapis.com/v1beta/models?pageSize=200";
            let resp = agent
                .get(url)
                .set("x-goog-api-key", api_key)
                .call()
                .map_err(|e| format_ureq_error("Gemini", e))?;
            let json: serde_json::Value = resp
                .into_json()
                .map_err(|e| format!("Failed to parse Gemini models list: {}", e))?;
            Ok(parse_gemini_models_json(&json))
        }
        AiProvider::OpenAiCompatible => {
            let api_key = ai.api_key.trim();
            if api_key.is_empty() {
                return Err("Enter your API key first to load available models.".into());
            }
            let base = if ai.base_url.trim().is_empty() {
                "https://api.openai.com/v1"
            } else {
                ai.base_url.trim().trim_end_matches('/')
            };
            let url = format!("{}/models", base);
            let resp = agent
                .get(&url)
                .set("Authorization", &format!("Bearer {}", api_key))
                .call()
                .map_err(|e| format_ureq_error("OpenAI-compatible", e))?;
            let json: serde_json::Value = resp
                .into_json()
                .map_err(|e| format!("Failed to parse models list: {}", e))?;
            let mut items: Vec<AiModelOption> = json["data"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m["id"].as_str())
                        .map(|id| AiModelOption {
                            id: id.to_string(),
                            display_name: id.to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            items.sort_by(|a, b| a.id.cmp(&b.id));
            items.dedup_by(|a, b| a.id == b.id);
            Ok(items)
        }
        AiProvider::Ollama => {
            let base = if ai.base_url.trim().is_empty() {
                "http://localhost:11434"
            } else {
                ai.base_url.trim().trim_end_matches('/')
            };
            let url = format!("{}/api/tags", base);
            let resp = agent
                .get(&url)
                .call()
                .map_err(|e| format_ureq_error("Ollama", e))?;
            let json: serde_json::Value = resp
                .into_json()
                .map_err(|e| format!("Failed to parse Ollama models list: {}", e))?;
            let mut items: Vec<AiModelOption> = json["models"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m["name"].as_str())
                        .map(|name| AiModelOption {
                            id: name.to_string(),
                            display_name: name.to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            items.sort_by(|a, b| a.id.cmp(&b.id));
            items.dedup_by(|a, b| a.id == b.id);
            Ok(items)
        }
    }
}

pub fn parse_gemini_models_json(json: &serde_json::Value) -> Vec<AiModelOption> {
    let mut items: Vec<AiModelOption> = json["models"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|m| {
                    let supports_generate = m["supportedGenerationMethods"]
                        .as_array()
                        .map(|methods| {
                            methods
                                .iter()
                                .any(|v| v.as_str() == Some("generateContent"))
                        })
                        .unwrap_or(false);
                    if !supports_generate {
                        return None;
                    }
                    let raw_name = m["name"].as_str()?;
                    let id = raw_name.strip_prefix("models/").unwrap_or(raw_name).trim();
                    if id.is_empty() || is_excluded_gemini_model(id) {
                        return None;
                    }
                    let display_name = m["displayName"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or(id)
                        .to_string();
                    Some(AiModelOption {
                        id: id.to_string(),
                        display_name,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    items.sort_by(|a, b| {
        gemini_model_tier(&a.id)
            .cmp(&gemini_model_tier(&b.id))
            .then_with(|| b.id.cmp(&a.id))
    });
    items.dedup_by(|a, b| a.id == b.id);
    items
}

fn is_excluded_gemini_model(id: &str) -> bool {
    let lower = id.to_lowercase();
    lower == "gemini-2.5-flash"
        || lower.contains("embedding")
        || lower.contains("imagen")
        || lower.contains("veo")
        || lower.contains("tts")
        || lower.contains("-image")
        || lower.contains("audio")
        || lower.contains("lyria")
        || lower.contains("aqa")
        || lower.contains("robotics")
}

fn gemini_model_tier(id: &str) -> u8 {
    let lower = id.to_lowercase();
    if lower.contains("flash-lite") {
        0
    } else if lower.contains("flash") {
        1
    } else {
        2
    }
}

pub fn normalize_gemini_model(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches("models/");
    if trimmed.is_empty() || trimmed == "gemini-2.5-flash" {
        "gemini-3.5-flash-lite".to_string()
    } else {
        trimmed.to_string()
    }
}

fn format_ureq_error(provider: &str, err: ureq::Error) -> String {
    match err {
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) {
                if let Some(msg) = json["error"]["message"].as_str() {
                    return format!("{} HTTP {}: {}", provider, code, msg);
                }
                if let Some(msg) = json["error"].as_str() {
                    return format!("{} HTTP {}: {}", provider, code, msg);
                }
            }
            let snippet: String = body.trim().chars().take(240).collect();
            if snippet.is_empty() {
                format!("{} request failed with HTTP {}", provider, code)
            } else {
                format!("{} HTTP {}: {}", provider, code, snippet)
            }
        }
        ureq::Error::Transport(t) => format!("{} transport error: {}", provider, t),
    }
}

pub fn parse_ai_response_json(
    raw: &str,
    engine_used: &str,
) -> Result<GeneratedRulesResult, String> {
    let json_slice = extract_json_object(raw)
        .ok_or_else(|| "AI response did not contain a valid JSON object".to_string())?;

    let mut payload: AiJsonPayload = serde_json::from_str(json_slice)
        .map_err(|e| format!("Failed to parse AI rule JSON: {}", e))?;

    if payload.rules.is_empty() {
        return Err("AI returned zero rules".into());
    }

    let mut extra_warnings = Vec::new();
    for rule in &mut payload.rules {
        rule.id = Uuid::new_v4().to_string();
        reassign_condition_ids(&mut rule.conditions);
        for action in &mut rule.actions {
            reassign_action_id(action);
            if let Action::DeletePermanently { confirmed, .. } = action {
                if *confirmed {
                    *confirmed = false;
                }
                extra_warnings.push(
                    "Permanent delete was set to unconfirmed for safety — confirm it in the visual rule editor before running."
                        .to_string(),
                );
            }
        }
    }
    payload.warnings.extend(extra_warnings);

    let rule_count = payload.rules.len();
    let explanation = if payload.explanation.trim().is_empty() {
        format!("Generated {} rule(s) using {}.", rule_count, engine_used)
    } else {
        payload.explanation
    };

    Ok(GeneratedRulesResult {
        rules: payload.rules,
        engine_used: engine_used.to_string(),
        explanation,
        warnings: payload.warnings,
        verifications: Vec::new(),
        sample_summary: None,
    })
}

fn build_user_prompt(prompt: &str, sample_summary: Option<&SampleFilesSummary>) -> String {
    let Some(summary) = sample_summary.filter(|s| !s.files.is_empty()) else {
        return prompt.to_string();
    };

    let mut lines = Vec::new();
    lines.push(format!("User goal: {}", prompt.trim()));
    lines.push(String::new());
    lines.push("Analyzed example file(s) selected by the user:".to_string());
    if !summary.shared_extensions.is_empty() {
        lines.push(format!(
            "- Shared extensions: {}",
            summary.shared_extensions.join(", ")
        ));
    }
    if let Some(kind) = summary.shared_kind {
        lines.push(format!("- Shared kind: {}", kind.display_name()));
    }
    if !summary.common_tokens.is_empty() {
        lines.push(format!(
            "- Common filename keywords: {}",
            summary.common_tokens.join(", ")
        ));
    }
    for f in summary.files.iter().take(8) {
        let mut entry = format!(
            "- File: '{}' (ext: '{}', kind: {}, size: {} bytes, modified: {})",
            f.file_name,
            f.extension,
            f.kind.display_name(),
            f.size_bytes,
            f.modified_at
        );
        if !f.metadata_hints.is_empty() {
            entry.push_str(&format!(" | metadata: {}", f.metadata_hints.join(", ")));
        }
        if let Some(ref preview) = f.text_preview {
            entry.push_str(&format!(" | text preview: \"{}\"", preview));
        }
        lines.push(entry);
    }
    lines.push(
        "Use both the user's goal and the analyzed example file traits so the generated rule(s) accurately match these example files and similar files.".to_string(),
    );
    lines.join("\n")
}

fn reassign_condition_ids(nodes: &mut [ConditionNode]) {
    for node in nodes {
        match node {
            ConditionNode::Condition { id, .. } => {
                *id = Uuid::new_v4().to_string();
            }
            ConditionNode::Group { id, children, .. } => {
                *id = Uuid::new_v4().to_string();
                reassign_condition_ids(children);
            }
        }
    }
}

fn reassign_action_id(action: &mut Action) {
    let new_id = Uuid::new_v4().to_string();
    match action {
        Action::Move { id, .. }
        | Action::Copy { id, .. }
        | Action::Rename { id, .. }
        | Action::SortIntoSubfolder { id, .. }
        | Action::Trash { id }
        | Action::DeletePermanently { id, .. }
        | Action::ArchiveZip { id, .. }
        | Action::RunCommand { id, .. }
        | Action::ContinueMatching { id } => *id = new_id,
    }
}

fn extract_json_object(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let stripped = if trimmed.starts_with("```") {
        let after_fence = trimmed
            .trim_start_matches("```json")
            .trim_start_matches("```")
            .trim();
        after_fence.strip_suffix("```").unwrap_or(after_fence).trim()
    } else {
        trimmed
    };
    let start = stripped.find('{')?;
    let end = stripped.rfind('}')?;
    if end >= start {
        Some(&stripped[start..=end])
    } else {
        None
    }
}

fn build_system_prompt(folder_name: Option<&str>, folder_path: Option<&str>) -> String {
    format!(
        r#"You are a rule compiler for Filo, a Windows automated file organizer similar to macOS Hazel.
Convert the user's plain-English request into valid Filo JSON matching this exact schema:
{{
  "rules": [
    {{
      "id": "temp",
      "name": "Short Rule Title",
      "enabled": true,
      "matchMode": "all" | "any" | "none",
      "conditions": [
        {{
          "nodeType": "condition",
          "id": "temp",
          "field": "name" | "fullName" | "extension" | "kind" | "size" | "dateCreated" | "dateModified" | "dateAdded" | "dateAccessed" | "contents" | "subfolderDepth" | "sourceUrl" | "sourceDomain" | "dateTaken" | "camera" | "imageWidth" | "imageHeight" | "imageOrientation" | "docAuthor" | "docTitle" | "docSubject" | "pageCount" | "audioArtist" | "audioAlbum" | "audioTitle" | "audioGenre" | "audioYear" | "audioBitrate" | "videoResolution" | "videoCodec" | "videoFps" | "mediaDuration" | "sha256" | "isDuplicate" | "parentFolder" | "fullPath" | "isHidden" | "isReadOnly" | "archiveContents",
          "operator": "is" | "isNot" | "contains" | "doesNotContain" | "startsWith" | "endsWith" | "matchesRegex" | "equals" | "greaterThan" | "lessThan" | "between" | "inLast" | "notInLast" | "before" | "after",
          "value": {{
            "text": "optional string",
            "number": 0,
            "numberMax": 0,
            "sizeUnit": "bytes" | "kb" | "mb" | "gb",
            "durationAmount": 7,
            "durationUnit": "minutes" | "hours" | "days" | "weeks" | "months",
            "date": "YYYY-MM-DD",
            "kind": "document" | "spreadsheet" | "presentation" | "image" | "video" | "audio" | "archive" | "installer" | "code" | "folder" | "other",
            "boolVal": true
          }},
          "caseSensitive": false
        }}
        // OR nested group:
        // {{ "nodeType": "group", "id": "temp", "matchMode": "any", "children": [...] }}
      ],
      "actions": [
        // Supported action objects:
        // {{ "type": "move", "id": "temp", "destination": "C:\\Path", "conflictPolicy": "autoRename" }}
        // {{ "type": "copy", "id": "temp", "destination": "C:\\Path", "conflictPolicy": "autoRename" }}
        // {{ "type": "rename", "id": "temp", "pattern": "{{date_created:YYYY-MM-DD}} - {{name}}.{{ext}}", "conflictPolicy": "autoRename" }}
        // {{ "type": "sortIntoSubfolder", "id": "temp", "pattern": "Images/{{date_modified:YYYY}}/{{date_modified:MM}}", "conflictPolicy": "autoRename" }}
        // {{ "type": "trash", "id": "temp" }}
        // {{ "type": "deletePermanently", "id": "temp", "confirmed": false }}
        // {{ "type": "archiveZip", "id": "temp", "destinationPattern": "Archives/{{name}}.zip", "deleteOriginal": false, "conflictPolicy": "autoRename" }}
        // {{ "type": "continueMatching", "id": "temp" }}
      ]
    }}
  ],
  "explanation": "Brief summary of the generated rules.",
  "warnings": []
}}

Tokens allowed in rename/sortIntoSubfolder/archiveZip patterns: {{name}}, {{ext}}, {{fullname}}, {{kind}}, {{parent}}, {{date_created:YYYY-MM-DD}}, {{date_modified:YYYY}}, {{date_modified:MM}}, {{date_accessed:YYYY-MM-DD}}, {{date_taken:YYYY-MM-DD}}, {{date_today:YYYY-MM-DD}}, {{source_domain}}, {{camera}}, {{width}}, {{height}}, {{orientation}}, {{doc_author}}, {{doc_title}}, {{pages}}, {{artist}}, {{album}}, {{title}}, {{track}}, {{genre}}, {{year}}, {{bitrate}}, {{resolution}}, {{codec}}, {{fps}}, {{duration}}, {{sha256_short}}, {{match:1}}, {{counter}}.
Use field "contents" (with "contains", "doesNotContain", or "matchesRegex" + optional {{match:1}} capture) to inspect text inside plain text files, PDFs (including scanned PDFs via Windows OCR), and Office documents (.docx, .xlsx, .pptx, .odt).
The user may write requests in English or Vietnamese. Keep all JSON keys, field/operator/action/kind enum values, and {{tokens}} strictly in English as specified above, while writing rule names and explanation in the same language as the user's request.
Prefer sortIntoSubfolder for organizing inside the watched folder, trash over deletePermanently, and always set confirmed=false if deletePermanently is requested.
Target folder context: name="{}", path="{}".
Return ONLY valid JSON."#,
        folder_name.unwrap_or("Watched Folder"),
        folder_path.unwrap_or("")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_fenced_ai_json_and_enforces_safe_delete_confirmation() {
        let sample = r#"```json
{
  "rules": [
    {
      "id": "1",
      "name": "Cleanup Temp",
      "enabled": true,
      "matchMode": "all",
      "conditions": [
        {
          "nodeType": "condition",
          "id": "c1",
          "field": "extension",
          "operator": "is",
          "value": { "text": "tmp" },
          "caseSensitive": false
        }
      ],
      "actions": [
        { "type": "deletePermanently", "id": "a1", "confirmed": true }
      ]
    }
  ],
  "explanation": "Deletes old .tmp files.",
  "warnings": []
}
```"#;

        let res = parse_ai_response_json(sample, "gemini").unwrap();
        assert_eq!(res.engine_used, "gemini");
        assert_eq!(res.rules.len(), 1);
        assert_ne!(res.rules[0].id, "1");
        assert!(matches!(
            res.rules[0].actions.as_slice(),
            [Action::DeletePermanently { confirmed: false, .. }]
        ));
        assert!(!res.warnings.is_empty());
    }

    #[test]
    fn normalizes_retired_gemini_model_and_parses_omitted_ids() {
        assert_eq!(normalize_gemini_model(""), "gemini-3.5-flash-lite");
        assert_eq!(
            normalize_gemini_model("models/gemini-2.5-flash"),
            "gemini-3.5-flash-lite"
        );
        assert_eq!(
            normalize_gemini_model("models/gemini-3.5-flash"),
            "gemini-3.5-flash"
        );

        let no_ids = r#"{
          "rules": [{
            "name": "PDF Sorter",
            "matchMode": "all",
            "conditions": [{
              "nodeType": "condition",
              "field": "extension",
              "operator": "is",
              "value": { "text": "pdf" }
            }],
            "actions": [{
              "type": "sortIntoSubfolder",
              "pattern": "PDFs"
            }]
          }],
          "explanation": "Moves PDFs"
        }"#;
        let res = parse_ai_response_json(no_ids, "gemini").unwrap();
        assert_eq!(res.rules.len(), 1);
        assert!(!res.rules[0].id.is_empty());
        assert!(res.rules[0].enabled);
    }

    #[test]
    fn builds_deduplicated_gemini_fallback_chain() {
        let chain = gemini_model_candidates("gemini-3.1-flash-lite");
        assert_eq!(
            chain,
            vec![
                "gemini-3.1-flash-lite",
                "gemini-3.5-flash-lite",
                "gemini-flash-lite-latest",
                "gemini-3.5-flash"
            ]
        );

        let default_chain = gemini_model_candidates("");
        assert_eq!(default_chain[0], "gemini-3.5-flash-lite");
        assert_eq!(default_chain.len(), 4);
    }

    #[test]
    fn filters_and_sorts_gemini_models() {
        let json = serde_json::json!({
            "models": [
                {
                    "name": "models/gemini-2.5-flash",
                    "displayName": "Gemini 2.5 Flash",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-2.5-flash-preview-tts",
                    "displayName": "Gemini 2.5 Flash TTS",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-3.1-flash-image",
                    "displayName": "Gemini 3.1 Flash Image",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/text-embedding-004",
                    "displayName": "Embedding",
                    "supportedGenerationMethods": ["embedContent"]
                },
                {
                    "name": "models/gemini-3.5-flash",
                    "displayName": "Gemini 3.5 Flash",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-3.1-flash-lite",
                    "displayName": "Gemini 3.1 Flash-Lite",
                    "supportedGenerationMethods": ["generateContent"]
                },
                {
                    "name": "models/gemini-3.5-flash-lite",
                    "displayName": "Gemini 3.5 Flash-Lite",
                    "supportedGenerationMethods": ["generateContent"]
                }
            ]
        });

        let parsed = parse_gemini_models_json(&json);
        let ids: Vec<&str> = parsed.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "gemini-3.5-flash-lite",
                "gemini-3.1-flash-lite",
                "gemini-3.5-flash"
            ]
        );
    }
}
