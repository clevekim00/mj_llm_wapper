//! Opt-in stateless context selection for text chat.
use serde::Deserialize;
use serde_json::{Value, json};
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Context {
    max_bytes: usize,
    #[serde(default)]
    glossary: Vec<String>,
    #[serde(default)]
    summary: String,
}
pub fn apply(req: &mut Value) -> Result<Option<Value>, &'static str> {
    let Some(config) = req.pointer("/metadata/context") else {
        return Ok(None);
    };
    let ctx: Context =
        serde_json::from_value(config.clone()).map_err(|_| "Invalid context options")?;
    let messages = req["messages"].as_array().ok_or("Expected messages")?;
    let first = usize::from(messages.first().is_some_and(|m| m["role"] == "system"));
    let n = messages.len();
    if n <= first
        || (n - first) % 2 != 1
        || messages.iter().enumerate().any(|(i, m)| {
            let role = if i < first {
                "system"
            } else if (i - first) % 2 == 0 {
                "user"
            } else {
                "assistant"
            };
            m["role"] != role || !m["content"].is_string() || m.get("tool_calls").is_some()
        })
    {
        return Err(
            "Context requires optional system, alternating user/assistant and final user text",
        );
    }
    let mut last = messages[n - 1].clone();
    let mut prefix = String::new();
    if !ctx.glossary.is_empty() {
        prefix.push_str(&format!("[Glossary]\n{}\n", ctx.glossary.join("\n")));
    }
    if !ctx.summary.is_empty() {
        prefix.push_str(&format!("[Summary]\n{}\n", ctx.summary));
    }
    if !prefix.is_empty() {
        last["content"] = json!(format!(
            "{prefix}[Request]\n{}",
            last["content"].as_str().unwrap()
        ));
    }
    let size = |m: &Value| m["content"].as_str().unwrap().len();
    let mut bytes = messages[..first].iter().map(size).sum::<usize>() + size(&last);
    if bytes > ctx.max_bytes {
        return Err("Required context exceeds max_bytes");
    }
    let mut start = n - 1;
    while start > first {
        let extra = size(&messages[start - 2]) + size(&messages[start - 1]);
        if bytes + extra > ctx.max_bytes {
            break;
        }
        bytes += extra;
        start -= 2;
    }
    let mut selected = messages[..first].to_vec();
    selected.extend_from_slice(&messages[start..n - 1]);
    selected.push(last);
    req["messages"] = Value::Array(selected);
    Ok(Some(json!({"bytes":bytes,"dropped_turns":(start-first)/2})))
}

#[test]
fn keeps_complete_recent_turns() {
    let mut q = json!({"metadata":{"context":{"max_bytes":6}},"messages":[{"role":"system","content":"s"},{"role":"user","content":"old"},{"role":"assistant","content":"old"},{"role":"user","content":"x"},{"role":"assistant","content":"y"},{"role":"user","content":"한"}]});
    assert_eq!(apply(&mut q).unwrap().unwrap()["dropped_turns"], 1);
    assert_eq!(q["messages"][1]["content"], "x");
    q["metadata"]["context"] = json!({"max_bytes":3});
    assert!(apply(&mut q).is_err());
    q["metadata"]["context"] = json!({"max_bytes":100,"summary":"요약","glossary":["A=가"]});
    apply(&mut q).unwrap();
    assert!(
        q["messages"][3]["content"]
            .as_str()
            .unwrap()
            .contains("A=가")
    );
}
