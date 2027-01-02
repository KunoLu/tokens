//! Covers the Ada replacement scenario in `features/local-client-usage.feature`.

use assert_cmd::Command;
use rusqlite::Connection;
use serde_json::{json, Value};
use std::{
    fs,
    time::{Duration, SystemTime},
};

#[test]
fn ada_replacement_requires_a_complete_scan_and_an_in_window_contribution() {
    let fixture = tempfile::tempdir().unwrap();
    let home = fixture.path().join("home");
    let config = fixture.path().join("config");
    let cache = config.join("cache");
    fs::create_dir(&home).unwrap();
    fs::create_dir_all(&cache).unwrap();
    fs::write(config.join("settings.json"), r#"{"timezone":"UTC"}"#).unwrap();
    let pricing =
        json!({"timestamp": SystemTime::UNIX_EPOCH.elapsed().unwrap().as_secs(), "data": {}});
    for source in ["litellm", "models-dev", "openrouter"] {
        fs::write(
            cache.join(format!("pricing-{source}.json")),
            pricing.to_string(),
        )
        .unwrap();
    }
    let database = fixture.path().join("fixture.db");
    let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", proxy.local_addr().unwrap());
    let preview = |replace| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_tokens"));
        cmd.env_clear()
            .current_dir(fixture.path())
            .env("HOME", &home)
            .env("USERPROFILE", &home)
            .env("TOKENS_CONFIG_DIR", &config)
            .env("TOKENS_API_TOKEN", "synthetic-ada-test-token")
            .env("TOKENS_DEVICE_ID", "ada-integration-test")
            .env("ADA_DB", &database)
            .env("XDG_CACHE_HOME", home.join(".cache"))
            .args([
                "submit",
                "--dry-run",
                "--json",
                "--client",
                "ada",
                "--since",
                "2025-08-30",
                "--until",
                "2025-08-31",
            ])
            .timeout(Duration::from_secs(10));
        if replace {
            cmd.arg("--replace");
        }
        for var in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "TOKENS_API_URL"] {
            cmd.env(var, &url);
        }
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            cmd.env("SystemRoot", root);
        }
        cmd.output().unwrap()
    };
    let assert_refused = |expected| {
        let result = preview(true);
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert!(!result.status.success(), "unexpected success: {stderr}");
        assert!(stderr.contains(expected), "{stderr}");
        assert!(result.stdout.is_empty(), "refusal must not emit a payload");
    };
    let assert_preview = |replace| {
        let result = preview(replace);
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice::<Value>(&result.stdout).unwrap()
    };
    let incomplete = "complete scan of the Ada database";
    assert_refused(incomplete);

    let conn = Connection::open(&database).unwrap();
    conn.execute_batch(r#"
        CREATE TABLE events (session_id TEXT, ts_ns INTEGER, kind TEXT,
                             tokens_in INTEGER, tokens_out INTEGER, payload BLOB);
        INSERT INTO events VALUES
          ('main',1756548001000000000,'assistant',10,5,
           '{"message_id":"call-1","model":"gpt-5","src":"openai|openai/gpt-5","usage":{"cost_usd":0.01}}'),
          ('broken',1756548002000000000,'assistant',9,4,'malformed'),
          ('retained',1756634401000000000,'assistant',14,6,
           '{"message_id":"call-3","model":"gpt-5","src":"openai|openai/gpt-5","usage":{"cost_usd":0.01}}');
    "#).unwrap();
    assert_refused(incomplete);
    for timestamp in [Some(0_i64), Some(-1), None] {
        conn.execute(
            r#"UPDATE events SET ts_ns = ?1, payload = '{"message_id":"call-2","model":"gpt-5"}'
               WHERE session_id = 'broken'"#,
            [timestamp],
        )
        .unwrap();
        assert_refused(incomplete);
    }
    let payload = assert_preview(false);
    assert_eq!(payload["contributions"][0]["date"], json!("2025-08-30"));
    assert_eq!(payload["contributions"][0]["totals"]["tokens"], json!(15));
    conn.execute_batch(
        r#"DELETE FROM events WHERE session_id != 'retained';
           INSERT INTO events VALUES
             ('mock-model',NULL,'assistant',9,4,'{"model":"mock"}'),
             ('mock-provider',0,'model_usage',9,4,'{"src":"protocol|mock/test"}'),
             ('non-usage',NULL,'user',9,4,'malformed'),
             ('no-tokens',NULL,'assistant',0,0,'malformed');"#,
    )
    .unwrap();

    let payload = assert_preview(true);
    let contributions = payload["contributions"].as_array().unwrap();
    assert_eq!(contributions.len(), 1);
    assert_eq!(contributions[0]["date"], json!("2025-08-31"));
    assert_eq!(contributions[0]["totals"]["tokens"], json!(20));
    assert_eq!(contributions[0]["clients"][0]["client"], json!("ada"));
    assert_eq!(
        payload["clientManifest"]["clients"],
        json!([{
            "client": "ada", "parserRevision": 1, "coverage": {
                "mode": "full", "start": "2025-08-30", "end": "2025-08-31", "missingData": "tombstone"
            }
        }])
    );
    conn.execute("DELETE FROM events WHERE session_id = 'retained'", [])
        .unwrap();
    assert_refused("found no ada contributions in 2025-08-30 to 2025-08-31; refusing an unanchored replacement");

    proxy.set_nonblocking(true).unwrap();
    assert_eq!(
        proxy.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
}
