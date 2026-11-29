use serde_json::{json, Value};
use std::{fs, process::Command};

#[test]
fn native_run_controls_return_view_and_recovery_result() {
    let home = std::env::temp_dir().join(format!("aicross-controls-{}", uuid::Uuid::new_v4()));
    let runs = home.join("runs");
    fs::create_dir_all(&runs).unwrap();
    fs::create_dir(home.join("graphs")).unwrap();
    let summary = runs.join("sample.json");
    let mut run = json!({
        "run_id":"sample", "graph_id":"graph", "status":"running",
        "project":home, "pid":0, "started_at":"", "updated_at":chrono::Utc::now().to_rfc3339()
    });
    fs::write(&summary, run.to_string()).unwrap();
    fs::write(
        home.join("graphs/graph.json"),
        r#"{"id":"graph","version":1}"#,
    )
    .unwrap();
    let rpc = |method: &str, payload: Value| -> Value {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_aicross"));
        cmd.env("AICROSS_HOME", &home);
        #[cfg(unix)]
        cmd.env("SHELL", "/usr/bin/false");
        let output = cmd
            .args(["__ui", method, &payload.to_string()])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let id = json!({"runId":"sample"});
    let view = rpc("run_cancel", id.clone());
    assert_eq!(view["runId"], "sample");
    assert_eq!(view["status"], "running");
    assert!(runs.join("sample.cancel").is_file());
    assert_eq!(rpc("run_recover", id.clone())["exit"], 1);
    run["status"] = json!("failed");
    fs::write(&summary, run.to_string()).unwrap();
    let check = rpc("run_recover", id);
    assert_eq!(check["exit"], 0);
    assert_eq!(check["report"]["rollback"], false);
    assert_eq!(fs::read_to_string(&summary).unwrap(), run.to_string());
    let rollback = rpc("run_recover", json!({"runId":"sample", "rollback":true}));
    assert_eq!(rollback["report"]["rollback"], true);
    assert!(rollback["message"].as_str().unwrap().contains("已核对"));
    assert_eq!(rollback["exit"], 0);
    fs::remove_dir_all(home).unwrap();
}
