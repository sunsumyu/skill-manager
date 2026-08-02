use crate::core::skill::Skill;
use serde_yaml::Value;

/// Frontmatter schema variants — one per built-in connector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolFormat {
    /// ZCode style.
    Standard,
    /// Antigravity style (writes category/risk/source/date_added defaults).
    Antigravity,
    /// Claude Code style (when_to_use, user-invocable).
    Claude,
    /// Codex CLI style.
    Codex,
}

/// Split markdown content into (frontmatter YAML, body).
/// The frontmatter excludes the `---` delimiters; the body starts after the
/// closing delimiter. Returns `(None, content)` when there is no frontmatter.
pub fn split_frontmatter(content: &str) -> (Option<&str>, &str) {
    let content = content.trim_start();
    if !content.starts_with("---") {
        return (None, content);
    }
    let rest = &content[3..];
    match rest.find("\n---") {
        Some(end) => {
            let fm = rest[..end].trim();
            let body = rest[end + 4..].trim_start();
            (Some(fm), body)
        }
        None => (None, content),
    }
}

/// Serialize a skill to a tool-specific SKILL.md string (frontmatter + body).
pub fn to_tool_format(skill: &Skill, format: ToolFormat) -> String {
    let mut map = serde_yaml::Mapping::new();

    fn put(map: &mut serde_yaml::Mapping, k: &str, v: Value) {
        map.insert(Value::String(k.to_string()), v);
    }
    fn put_opt(map: &mut serde_yaml::Mapping, k: &str, v: Option<&String>) {
        if let Some(val) = v {
            put(map, k, Value::String(val.clone()));
        }
    }
    fn put_bool(map: &mut serde_yaml::Mapping, k: &str, v: Option<bool>) {
        if let Some(val) = v {
            put(map, k, Value::Bool(val));
        }
    }

    put(&mut map, "name", Value::String(skill.name.clone()));
    put(&mut map, "description", Value::String(skill.description.clone()));

    match format {
        ToolFormat::Standard => {
            put_opt(&mut map, "category", skill.frontmatter.category.as_ref());
            put_opt(&mut map, "risk", skill.frontmatter.risk.as_ref());
            put_opt(&mut map, "source", skill.frontmatter.source.as_ref());
            put_opt(&mut map, "date_added", skill.frontmatter.date_added.as_ref());
            put_bool(&mut map, "disable-model-invocation", skill.frontmatter.disable_model_invocation);
        }
        ToolFormat::Antigravity => {
            let cat = skill.frontmatter.category.clone().unwrap_or_else(|| "general".into());
            let risk = skill.frontmatter.risk.clone().unwrap_or_else(|| "safe".into());
            let src = skill.frontmatter.source.clone().unwrap_or_else(|| "community".into());
            let date = skill.frontmatter.date_added.clone()
                .unwrap_or_else(|| chrono::Local::now().format("%Y-%m-%d").to_string());
            put(&mut map, "category", Value::String(cat));
            put(&mut map, "risk", Value::String(risk));
            put(&mut map, "source", Value::String(src));
            put(&mut map, "date_added", Value::String(date));
        }
        ToolFormat::Claude => {
            put_opt(&mut map, "when_to_use", skill.frontmatter.when_to_use.as_ref());
            put_bool(&mut map, "disable-model-invocation", skill.frontmatter.disable_model_invocation);
            put_bool(&mut map, "user-invocable", skill.frontmatter.user_invocable);
        }
        ToolFormat::Codex => {
            put_opt(&mut map, "category", skill.frontmatter.category.as_ref());
            put_opt(&mut map, "risk", skill.frontmatter.risk.as_ref());
        }
    }

    // tags: Standard / Antigravity / Codex（原始 connector 行为，Claude 不输出）
    if format != ToolFormat::Claude {
        if let Some(tags) = &skill.frontmatter.tags {
            let seq: Vec<Value> = tags.iter().map(|t| Value::String(t.clone())).collect();
            put(&mut map, "tags", Value::Sequence(seq));
        }
    }

    // 保留工具特定的 raw 字段（合并进 YAML mapping，保证输出合法 YAML）
    for (k, v) in &skill.frontmatter.raw {
        if let Ok(yaml_val) = serde_yaml::to_value(v) {
            map.insert(Value::String(k.clone()), yaml_val);
        }
    }

    let mut front = String::from("---\n");
    front.push_str(&serde_yaml::to_string(&Value::Mapping(map))
        .expect("serializing a YAML mapping cannot fail"));
    front.push_str("---\n\n");
    front.push_str(&skill.body);
    front
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connector::fs::parse_frontmatter;
    use crate::core::skill::{Frontmatter, Skill, SyncStatus, ToolKind};

    fn sample_skill() -> Skill {
        let mut fm = Frontmatter::default();
        fm.name = Some("my-skill".into());
        fm.description = Some("A test skill".into());
        fm.category = Some("testing".into());
        fm.tags = Some(vec!["a".into(), "b".into()]);
        fm.raw.insert("x-custom".into(), serde_json::json!({"k": "v"}));
        Skill {
            name: "my-skill".into(),
            description: "A test skill".into(),
            source_tool: ToolKind::ZCode,
            source_path: std::path::PathBuf::from("/tmp/my-skill/SKILL.md"),
            frontmatter: fm,
            body: "# Hello\n\nBody text".into(),
            tags: vec!["a".into(), "b".into()],
            enabled: true,
            sync_status: SyncStatus::Untracked,
        }
    }

    #[test]
    fn test_split_frontmatter_basic() {
        let content = "---\nname: x\ndescription: d\n---\n# Body\n";
        let (fm, body) = split_frontmatter(content);
        assert_eq!(fm, Some("name: x\ndescription: d"));
        assert_eq!(body, "# Body\n");
    }

    #[test]
    fn test_split_frontmatter_none() {
        let (fm, body) = split_frontmatter("# Just a body\n");
        assert_eq!(fm, None);
        assert_eq!(body, "# Just a body\n");
    }

    #[test]
    fn test_split_frontmatter_closing_in_body() {
        let content = "---\nname: x\n---\n# Body\n---\nmore\n";
        let (fm, body) = split_frontmatter(content);
        assert_eq!(fm, Some("name: x"));
        assert_eq!(body, "# Body\n---\nmore\n");
    }

    #[test]
    fn test_roundtrip_standard_and_codex() {
        let s = sample_skill();
        for fmt in [ToolFormat::Standard, ToolFormat::Codex] {
            let out = to_tool_format(&s, fmt);
            let (fm_yaml, body) = split_frontmatter(&out);
            assert_eq!(body, "# Hello\n\nBody text");
            let parsed = parse_frontmatter(fm_yaml.expect("has frontmatter")).unwrap();
            assert_eq!(parsed.name.as_deref(), Some("my-skill"));
            assert_eq!(parsed.description.as_deref(), Some("A test skill"));
            assert_eq!(parsed.category.as_deref(), Some("testing"));
            assert_eq!(parsed.tags, Some(vec!["a".into(), "b".into()]));
            assert!(parsed.raw.contains_key("x-custom"));
        }
    }

    #[test]
    fn test_roundtrip_antigravity_defaults() {
        let s = sample_skill();
        let out = to_tool_format(&s, ToolFormat::Antigravity);
        let (fm_yaml, body) = split_frontmatter(&out);
        assert_eq!(body, "# Hello\n\nBody text");
        let parsed = parse_frontmatter(fm_yaml.unwrap()).unwrap();
        assert_eq!(parsed.name.as_deref(), Some("my-skill"));
        assert_eq!(parsed.category.as_deref(), Some("testing"));
        // Antigravity 写入默认值 date_added
        assert!(parsed.date_added.is_some());
    }

    #[test]
    fn test_roundtrip_claude() {
        let s = sample_skill();
        let out = to_tool_format(&s, ToolFormat::Claude);
        let (fm_yaml, body) = split_frontmatter(&out);
        assert_eq!(body, "# Hello\n\nBody text");
        let parsed = parse_frontmatter(fm_yaml.unwrap()).unwrap();
        assert_eq!(parsed.name.as_deref(), Some("my-skill"));
        assert_eq!(parsed.description.as_deref(), Some("A test skill"));
        // Claude 不输出 category/tags（原始 connector 行为）
        assert!(parsed.category.is_none());
        assert_eq!(parsed.tags, None);
        assert!(parsed.raw.contains_key("x-custom"));
    }

    #[test]
    fn test_description_with_quotes_roundtrips() {
        let mut s = sample_skill();
        s.description = "He said \"hi\" then left".into();
        let out = to_tool_format(&s, ToolFormat::Standard);
        let (fm_yaml, _) = split_frontmatter(&out);
        let parsed = parse_frontmatter(fm_yaml.unwrap()).unwrap();
        assert_eq!(parsed.description.as_deref(), Some("He said \"hi\" then left"));
    }

    #[test]
    fn test_connector_output_single_frontmatter() {
        use crate::connector::antigravity::AntigravityConnector;
        use crate::connector::claude::ClaudeConnector;
        use crate::connector::codex::CodexConnector;
        use crate::connector::format::{to_tool_format, ToolFormat};
        use crate::connector::traits::Connector;
        use crate::connector::zcode::ZCodeConnector;

        let s = sample_skill();
        let cases: Vec<(Box<dyn Connector>, &str, ToolFormat)> = vec![
            (
                Box::new(ZCodeConnector::with_dirs(vec![])),
                "zcode",
                ToolFormat::Standard,
            ),
            (
                Box::new(AntigravityConnector::with_dirs(vec![])),
                "antigravity",
                ToolFormat::Antigravity,
            ),
            (
                Box::new(ClaudeConnector::with_dirs(vec![])),
                "claude",
                ToolFormat::Claude,
            ),
            (
                Box::new(CodexConnector::with_dirs(vec![])),
                "codex",
                ToolFormat::Codex,
            ),
        ];
        for (connector, label, fmt) in cases {
            let out = connector.to_tool_format(&s);
            assert!(
                out.starts_with("---\n"),
                "{} output must start with ---", label
            );
            let count = out.matches("---").count();
            assert_eq!(
                count, 2,
                "{} output must have exactly two --- delimiters, got {} in:\n{}",
                label, count, out
            );
            // Delegation-shaped: connector output must be byte-identical to the shared
            // serializer. The old hand-rolled serializer emitted different YAML (quoted
            // scalars, flow-style tags, flattened raw values), so this equality is what
            // actually distinguishes the delegated implementation from the old one.
            let expected = to_tool_format(&s, fmt);
            assert_eq!(
                out, expected,
                "{} output must equal shared serializer output", label
            );
        }
    }
}
