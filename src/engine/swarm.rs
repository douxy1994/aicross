//! 蜂群运行时：拆分结果的解析、工作节点绑定，以及 worktree 的确定性合并。
//!
//! 这里不拉起模型，也不修改预设、资源或设置。模型调用仍由 `dispatch` 完成；
//! 本模块只消费节点结果，确保每一个合并动作都能预检、可回滚并留下快照。

use crate::orchestration::{Graph, GraphNode, Message, Reply, SwarmItem, Target};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

const MAX_TITLE_CHARS: usize = 240;
const MAX_ACCEPT_CHARS: usize = 4_000;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct SwarmPlanItem {
    pub title: String,
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub accept: String,
}

/// 解析拆分器的输出。优先识别 JSON 数组、`{"items": [...]}` 以及 JSON 围栏；
/// 解析失败时保留编号条目，最后才把整段作为一个任务。`limit` 是最终 worker
/// 数，而非提示词里写出的建议值；超出部分合并进最后一件，避免丢任务。
pub(crate) fn parse_items(text: &str, limit: usize) -> Vec<SwarmPlanItem> {
    let mut items = json_items(text).unwrap_or_default();
    if items.is_empty() {
        items = numbered_items(text);
    }
    if items.is_empty() && !text.trim().is_empty() {
        items.push(SwarmPlanItem {
            title: compact(text, MAX_TITLE_CHARS),
            ..SwarmPlanItem::default()
        });
    }
    normalize_items(&mut items);
    fold_items(items, limit.max(1))
}

fn json_items(text: &str) -> Option<Vec<SwarmPlanItem>> {
    let candidates = fenced_json(text).into_iter().chain(json_spans(text));
    for candidate in candidates {
        let value: Value = serde_json::from_str(candidate.trim()).ok()?;
        let array = match value {
            Value::Array(items) => items,
            Value::Object(mut object) => object
                .remove("items")
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default(),
            _ => vec![],
        };
        let parsed = array
            .into_iter()
            .filter_map(|value| {
                let object = value.as_object()?;
                let title = object
                    .get("title")
                    .and_then(Value::as_str)
                    .or_else(|| object.get("name").and_then(Value::as_str))
                    .unwrap_or("")
                    .trim();
                if title.is_empty() {
                    return None;
                }
                let files = match object.get("files") {
                    Some(Value::Array(values)) => values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect(),
                    Some(Value::String(value)) => value
                        .split([',', '\n'])
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect(),
                    _ => vec![],
                };
                let accept = object
                    .get("accept")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                Some(SwarmPlanItem {
                    title: title.to_string(),
                    files,
                    accept,
                })
            })
            .collect::<Vec<_>>();
        if !parsed.is_empty() {
            return Some(parsed);
        }
    }
    None
}

fn fenced_json(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("```") {
        let after = &rest[start + 3..];
        let body = after
            .strip_prefix("json")
            .or_else(|| after.strip_prefix("JSON"))
            .unwrap_or(after);
        let body = body.strip_prefix('\n').unwrap_or(body);
        let Some(end) = body.find("```") else { break };
        out.push(body[..end].trim().to_string());
        rest = &body[end + 3..];
    }
    out
}

/// 找最小的平衡 JSON 数组/对象，而不是把自然语言中的大括号误当 JSON。
fn json_spans(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    for (start, byte) in bytes.iter().enumerate() {
        if !matches!(byte, b'[' | b'{') { continue }
        let mut depth = 0usize;
        let mut quoted = false;
        let mut escaped = false;
        for end in start..bytes.len() {
            let b = bytes[end];
            if quoted {
                if escaped { escaped = false; }
                else if b == b'\\' { escaped = true; }
                else if b == b'"' { quoted = false; }
                continue;
            }
            if b == b'"' { quoted = true; continue; }
            if b == b'[' || b == b'{' { depth += 1; }
            if b == b']' || b == b'}' {
                if depth == 0 { break; }
                depth -= 1;
                if depth == 0 {
                    let candidate = &text[start..=end];
                    if serde_json::from_str::<Value>(candidate).is_ok() {
                        out.push(candidate.to_string());
                    }
                    break;
                }
            }
        }
        if out.len() >= 4 { break; }
    }
    out
}

fn numbered_items(text: &str) -> Vec<SwarmPlanItem> {
    let mut items = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let mut chars = line.char_indices();
        let Some((_, first)) = chars.next() else { continue };
        let mut end = 0;
        if first.is_ascii_digit() {
            while let Some((index, c)) = chars.next() {
                if !c.is_ascii_digit() { end = index; break; }
            }
            if end == 0 { continue; }
            let rest = &line[end..];
            if !rest.starts_with('.') && !rest.starts_with(')') && !rest.starts_with('、') { continue; }
            end += rest.chars().next().unwrap().len_utf8();
        } else if matches!(first, '-' | '*' | '•') {
            end = first.len_utf8();
        } else { continue; }
        let title = line[end..].trim();
        if !title.is_empty() {
            items.push(SwarmPlanItem { title: title.to_string(), ..Default::default() });
        }
    }
    items
}

fn normalize_items(items: &mut [SwarmPlanItem]) {
    for item in items {
        item.title = compact(&item.title, MAX_TITLE_CHARS);
        item.accept = compact(&item.accept, MAX_ACCEPT_CHARS);
        let mut seen = HashSet::new();
        item.files.retain(|file| {
            let file = file.trim();
            !file.is_empty() && seen.insert(file.to_string())
        });
        item.files = item.files.iter().map(|file| file.trim().to_string()).collect();
    }
}

fn fold_items(mut items: Vec<SwarmPlanItem>, limit: usize) -> Vec<SwarmPlanItem> {
    if items.len() <= limit { return items; }
    let mut tail = items.split_off(limit - 1);
    let mut folded = items;
    let mut last = tail.remove(0);
    for item in tail.drain(..) {
        if !item.title.is_empty() { last.title.push_str("；"); last.title.push_str(&item.title); }
        for file in item.files {
            if !last.files.contains(&file) { last.files.push(file); }
        }
        if !item.accept.is_empty() {
            if !last.accept.is_empty() { last.accept.push('\n'); }
            last.accept.push_str(&item.accept);
        }
    }
    normalize_items(std::slice::from_mut(&mut last));
    folded.push(last);
    folded
}

pub(crate) fn scoped_prompt(base: &str, item: &SwarmPlanItem) -> String {
    let files = if item.files.is_empty() { "（拆分器未声明文件范围，先确认后再改）".into() }
        else { item.files.join("、") };
    let accept = if item.accept.is_empty() { "按原任务要求验证".into() } else { item.accept.clone() };
    format!(
        "{base}\n\n[蜂群工作项]\n目标：{}\n文件范围：{}\n验收：{}\n只修改文件范围内的内容；超出范围先汇报，不要替代其他工作项。",
        item.title, files, accept
    )
}

/// 将拆分结果绑定为真实的第二阶段 worktree 节点。只为实际条目创建节点，
/// 因此多余位置自然被裁掉；`items` 已在解析时把溢出合并进最后一件。
pub(crate) fn bind_workers(
    graph: &Graph,
    splitter_id: &str,
    items: &[SwarmPlanItem],
    seats: &[Target],
    ids: &mut dyn FnMut() -> String,
    clock: &mut dyn FnMut() -> DateTime<Utc>,
) -> (Graph, Vec<String>) {
    let Some(splitter) = graph.nodes.get(splitter_id) else { return (graph.clone(), vec![]) };
    let base_prompt = splitter.user.text.clone();
    bind_workers_with_prompt(graph, splitter_id, items, seats, &base_prompt, ids, clock)
}

/// `bind_workers` 的生产入口。拆分器的 `user.text` 是固定模板，生产派发必须
/// 传入用户原始任务，避免把模板或截断后的上下文当成工作目标。
pub(crate) fn bind_workers_with_prompt(
    graph: &Graph,
    splitter_id: &str,
    items: &[SwarmPlanItem],
    seats: &[Target],
    base_prompt: &str,
    ids: &mut dyn FnMut() -> String,
    clock: &mut dyn FnMut() -> DateTime<Utc>,
) -> (Graph, Vec<String>) {
    let Some(splitter) = graph.nodes.get(splitter_id) else { return (graph.clone(), vec![]) };
    let fallback = splitter.target.clone().unwrap_or_default();
    let mut next = graph.clone();
    let mut made = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let id = ids();
        let mut target = seats.get(index).cloned().unwrap_or_else(|| fallback.clone());
        target.role = "执行".into();
        target.write = "worktree".into();
        target.visibility = "共享".into();
        let node = GraphNode {
            id: id.clone(),
            kind: "turn".into(),
            parents: vec![splitter_id.to_string()],
            user: Message { text: scoped_prompt(base_prompt, item), attachments: vec![] },
            reply: Some(Reply { status: "draft".into(), ..Reply::default() }),
            target: Some(target),
            swarm: Some(SwarmItem { title: item.title.clone(), item: (index + 1) as u32, files: item.files.clone(), accept: item.accept.clone() }),
            created_at: crate::engine::rfc3339(clock()),
            ..GraphNode::default()
        };
        next.nodes.insert(id.clone(), node);
        made.push(id);
    }
    (next, made)
}

/// 将拆分结果绑定到盖章时已经存在的第二阶段位置。未使用的位置会从图上
/// 剪掉，并同步清理验收节点的父边；因此实际 worktree 数由真实 stage2
/// 位置决定，而不是由设置值或拆分器自报数决定。
pub(crate) fn bind_existing_workers(
    graph: &Graph,
    splitter_id: &str,
    items: &[SwarmPlanItem],
    worker_ids: &[String],
    base_prompt: &str,
) -> (Graph, Vec<String>) {
    let Some(_) = graph.nodes.get(splitter_id) else { return (graph.clone(), vec![]) };
    if items.is_empty() || worker_ids.is_empty() { return (graph.clone(), vec![]) }
    let selected = worker_ids.iter().take(items.len()).cloned().collect::<Vec<_>>();
    let remove: HashSet<String> = worker_ids.iter().skip(selected.len()).cloned().collect();
    let mut next = graph.clone();
    for id in &remove { next.nodes.shift_remove(id); }
    for node in next.nodes.values_mut() {
        node.parents.retain(|parent| !remove.contains(parent));
    }
    for (index, id) in selected.iter().enumerate() {
        let Some(node) = next.nodes.get_mut(id) else { continue };
        let item = &items[index];
        let mut target = node.target.clone().unwrap_or_default();
        target.role = "执行".into();
        target.write = "worktree".into();
        target.visibility = "共享".into();
        node.target = Some(target);
        node.user.text = scoped_prompt(base_prompt, item);
        node.reply = Some(Reply { status: "draft".into(), ..Reply::default() });
        node.swarm = Some(SwarmItem { title: item.title.clone(), item: (index + 1) as u32, files: item.files.clone(), accept: item.accept.clone() });
    }
    (next, selected)
}

fn compact(value: &str, max: usize) -> String {
    let value = value.trim();
    value.chars().take(max).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orchestration::{Graph, GraphNode, Target};

    #[test]
    fn parses_fenced_json_and_folds_overflow() {
        let text = "```json\n{\"items\":[{\"title\":\"A\",\"files\":[\"src/a/**\"],\"accept\":\"a\"},{\"title\":\"B\",\"files\":[\"src/b/**\"],\"accept\":\"b\"},{\"title\":\"C\",\"files\":[\"src/c/**\"],\"accept\":\"c\"}]}\n```";
        let got = parse_items(text, 2);
        assert_eq!(got.len(), 2); assert_eq!(got[0].title, "A"); assert!(got[1].title.contains("B") && got[1].title.contains("C")); assert_eq!(got[1].files.len(), 2);
    }
    #[test]
    fn numbered_and_single_fallbacks_are_deterministic() {
        assert_eq!(parse_items("1. first\n2) second", 4).iter().map(|i| i.title.clone()).collect::<Vec<_>>(), vec!["first", "second"]);
        assert_eq!(parse_items("plain request", 4)[0].title, "plain request");
    }
    #[test]
    fn binds_scoped_worktree_nodes_and_prunes_seats() {
        let splitter = GraphNode { id: "split".into(), user: Message { text: "base".into(), ..Default::default() }, target: Some(Target { agent: "codex".into(), model: "m".into(), ..Default::default() }), ..Default::default() };
        let graph = Graph { nodes: indexmap::IndexMap::from([("split".into(), splitter)]), ..Default::default() };
        let items = parse_items("[{\"title\":\"one\",\"files\":[\"src/a/**\"]}]", 4);
        let mut n = 0; let (graph, ids) = bind_workers(&graph, "split", &items, &[Target::default(), Target::default()], &mut || { n += 1; format!("n{n}") }, &mut Utc::now);
        assert_eq!(ids.len(), 1); let node = &graph.nodes[&ids[0]]; assert_eq!(node.target.as_ref().unwrap().write, "worktree"); assert!(node.user.text.contains("src/a/**"));
    }
}
