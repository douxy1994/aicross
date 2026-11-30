//! Shared one-click setup for the native and Tauri panels. All writes use the
//! injected roots; installation and recommendation retain their own file locks.
use crate::{hosts, orchestration, recommend, skill_install, slash};
use serde_json::{json, Value};
use std::path::Path;

fn ensure_shortcuts(root: &Path, home: &Path, host: &str) -> Result<(), String> {
    if !hosts::HOST_IDS.contains(&host) {
        return Ok(());
    }
    let list =
        slash::slash_add_all_at(root, home, host, slash::DEFAULT_PREFIX).map_err(|(_, m)| m)?;
    for mode in list["modes"].as_array().into_iter().flatten() {
        let cmd = &mode["command"];
        let Some(name) = cmd["name"].as_str() else {
            return Err(format!("快捷命令未写入：{}", mode["modeName"]));
        };
        if cmd["state"] != slash::STATE_WRITTEN || cmd["stale"] == true {
            slash::slash_add_at(
                root,
                home,
                host,
                name,
                cmd["mode"].as_str().unwrap_or(""),
                cmd["note"].as_str().unwrap_or(""),
            )
            .map_err(|(_, m)| m)?;
        }
    }
    Ok(())
}

/// Retired dispatch targets can also be present as fallbacks on otherwise valid
/// manual seats. Keep those seats intact; vacant primary slots are recommended
/// again using the normal per-host eligibility rules.
pub(crate) fn clear_retired_seats(section: &mut orchestration::HostModes) -> bool {
    let mut changed = false;
    for slot in section.seats.values_mut().flatten().flatten() {
        if let Some(seat) = slot {
            if crate::agent_catalog::is_retired_agy(&seat.agent) {
                *slot = None;
                changed = true;
            } else if seat
                .fallback
                .as_ref()
                .is_some_and(|fallback| crate::agent_catalog::is_retired_agy(&fallback.agent))
            {
                seat.fallback = None;
                changed = true;
            }
        }
    }
    changed
}

fn has_seats(section: &orchestration::HostModes) -> bool {
    section
        .seats
        .values()
        .flatten()
        .flatten()
        .flatten()
        .any(|s| !s.model.is_empty() && !crate::agent_catalog::is_retired_agy(&s.agent))
}

pub(crate) fn all_hosts_at(
    root: &Path,
    home: &Path,
    selected: Option<&str>,
    endpoint: Option<&str>,
) -> Result<Value, String> {
    let hosts = hosts::list_hosts_at(root, home, endpoint)?;
    if hosts.is_empty() {
        return Err("未检测到编程软件，请先探测本机资源".into());
    }
    let modes = orchestration::modes_from_strict(root)?;
    let configured = |id: &str| modes.hosts.get(id).is_some_and(has_seats);
    if selected.is_some_and(|id| !hosts.iter().any(|h| h.id == id)) {
        return Err("所选软件未在本机检测到".into());
    }
    // Don't use an empty, newly detected host as a template for existing users.
    let source = selected
        .filter(|id| configured(id))
        .or_else(|| {
            hosts
                .iter()
                .find(|h| configured(&h.id))
                .map(|h| h.id.as_str())
        })
        .or(selected)
        .unwrap_or(&hosts[0].id);
    let sync = crate::engine::load_settings(root).sync_all_hosts;
    let mut notes = Vec::new();
    let mut synced = 0;
    let recommend_host = |id: &str, notes: &mut Vec<String>| -> Result<(), String> {
        let v = recommend::recommend_at_home(root, home, Some(id), None, false, endpoint)
            .map_err(|(_, m)| m)?;
        notes.extend(
            v["notes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|note| format!("{id}：{note}")),
        );
        Ok(())
    };
    if sync {
        // One write propagates from the selected source. Recommending again from
        // every destination would feed its reviewer exceptions back into the source.
        recommend_host(source, &mut notes)?;
    }
    for h in &hosts {
        let result = (|| {
            if !sync {
                recommend_host(&h.id, &mut notes)?;
            }
            notes.extend(skill_install::ensure_host_skill(home, &h.id)?);
            ensure_shortcuts(root, home, &h.id)?;
            if !orchestration::modes_from_strict(root)?
                .hosts
                .get(&h.id)
                .is_some_and(has_seats)
            {
                return Err("尚无可用模型，请在资源页验证模型后重新推荐".to_string());
            }
            Ok(())
        })();
        match result {
            Ok(()) => synced += 1,
            Err(message) => notes.push(format!("{} 配置未完成：{message}", h.name)),
        }
    }
    Ok(json!({"synced": synced, "total": hosts.len(), "notes": notes}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn setup_uses_injected_home_and_repairs_missing_command_without_replacing_external_skill() {
        let home = crate::paths::test_temp_dir().join(uuid::Uuid::new_v4().to_string());
        let root = home.join(".aicross");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("resources.json"), serde_json::to_vec(&json!({"version":1,
            "extraHosts":["agy"], "agents":[{"id":"claude","name":"Claude Code","detected":true,
              "models":[{"id":"sonnet","agent":"claude","vendor":"Anthropic","verification":"native"}]},
              {"id":"codex","name":"Codex","detected":true,"models":[{"id":"gpt-test",
                "agent":"codex","vendor":"OpenAI","verification":"native"}]}]})).unwrap()).unwrap();
        let external = home.join(".gemini/config/skills/ai-cross");
        fs::create_dir_all(&external).unwrap();
        fs::write(external.join("SKILL.md"), "external").unwrap();
        assert!(hosts::detect_extra_hosts(&home, None).contains(&"agy".to_string()));
        // The retired child must be replaced even if it was chosen manually.
        let mut modes = orchestration::modes_from_strict(&root).unwrap();
        let source = orchestration::host_section_mut(&mut modes, "codex");
        source.review_mode = "builtin-jury".into();
        source.default_mode = "builtin-swarm".into();
        source.seats.insert(
            "builtin-economy".into(),
            vec![vec![Some(orchestration::SeatChoice {
                agent: "agy".into(),
                model: "retired-model".into(),
                ..Default::default()
            })]],
        );
        source.seats.insert(
            "builtin-swarm".into(),
            vec![vec![Some(orchestration::SeatChoice {
                agent: "codex".into(),
                model: "gpt-test".into(),
                thinking: "高".into(),
                fallback: Some(orchestration::FallbackTarget {
                    agent: "Antigravity".into(),
                    model: "retired-backup".into(),
                    ..Default::default()
                }),
                ..Default::default()
            })]],
        );
        orchestration::save_modes_in(&root, &modes).unwrap();
        let v = all_hosts_at(&root, &home, Some("codex"), None).unwrap();
        assert_eq!(v["synced"], 3, "{v}");
        let modes = orchestration::modes_from_strict(&root).unwrap();
        for host in ["claude", "codex", "agy"] {
            let section = &modes.hosts[host];
            assert_eq!(section.review_mode, "builtin-jury");
            assert_eq!(section.default_mode, "builtin-swarm");
            let replacement = section.seats["builtin-economy"][0][0].as_ref().unwrap();
            assert!(replacement.is_recommended() && !replacement.model.is_empty());
            let manual = section.seats["builtin-swarm"][0][0].as_ref().unwrap();
            assert_eq!((&*manual.model, &*manual.thinking), ("gpt-test", "高"));
            assert!(manual.fallback.is_none());
            let mut copy = section.clone();
            assert!(
                !clear_retired_seats(&mut copy),
                "{host} still has a retired target"
            );
        }
        for host in ["claude", "codex"] {
            let path = slash::command_path(&home, host, "ax-swarm");
            assert!(fs::read_to_string(path)
                .unwrap()
                .contains(&format!("--host {host}")));
        }
        let path = slash::command_path(&home, "claude", "ax-blind");
        fs::remove_file(&path).unwrap();
        assert_eq!(all_hosts_at(&root, &home, None, None).unwrap()["synced"], 3);
        assert!(path.is_file());
        assert_eq!(
            fs::read_to_string(external.join("SKILL.md")).unwrap(),
            "external"
        );
        let marker = root.join("engine-path.txt");
        crate::paths::register_engine_at(&root).unwrap();
        assert_eq!(
            Path::new(fs::read_to_string(marker).unwrap().trim()),
            std::env::current_exe().unwrap()
        );
        fs::remove_dir_all(home).unwrap();
    }
}
