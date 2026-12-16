//! Turns a network list into a HAR 1.2 document, the format that browser
//! developer tools and many analysis programs read.

use serde_json::{Value, json};

fn headers(entry: &Value, name: &str) -> Vec<Value> {
    entry[name]
        .as_array()
        .into_iter()
        .flatten()
        .map(|header| json!({ "name": header[0], "value": header[1] }))
        .collect()
}

/// The HAR document for the result of `page.network` with headers.
/// `started` is the time of the list's first moment, as an ISO 8601 text.
pub fn document(network: &Value, started: &str) -> Value {
    let entries: Vec<Value> = network["requests"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let duration = entry["duration_ms"].as_u64();
            let query: Vec<Value> = entry["url"]
                .as_str()
                .and_then(|address| url::Url::parse(address).ok())
                .map(|address| {
                    address
                        .query_pairs()
                        .map(|(name, value)| json!({ "name": name, "value": value }))
                        .collect()
                })
                .unwrap_or_default();
            let mut item = json!({
                "startedDateTime": started,
                "time": duration.unwrap_or(0),
                "request": {
                    "method": entry["method"],
                    "url": entry["url"],
                    "httpVersion": "",
                    "cookies": [],
                    "headers": headers(entry, "request_headers"),
                    "queryString": query,
                    "headersSize": -1,
                    "bodySize": -1,
                },
                "response": {
                    "status": entry["status"],
                    "statusText": "",
                    "httpVersion": "",
                    "cookies": [],
                    "headers": headers(entry, "response_headers"),
                    "content": {
                        "size": entry["size"],
                        "mimeType": entry["mime"],
                    },
                    "redirectURL": "",
                    "headersSize": -1,
                    "bodySize": entry["size"],
                },
                "cache": {},
                "timings": {
                    "send": 0,
                    "wait": duration.map_or(-1, |ms| ms as i64),
                    "receive": 0,
                },
                // When the request began, in milliseconds after the tab
                // came under automation.
                "_startedMs": entry["started_ms"],
            });
            if let Some(error) = entry["error"].as_str() {
                item["response"]["_error"] = json!(error);
            }
            // The body the page reported sending, when the list has it.
            if let Some(body) = entry["request_body"].as_str() {
                let mime = entry["request_headers"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|header| {
                        header[0]
                            .as_str()
                            .is_some_and(|name| name.eq_ignore_ascii_case("content-type"))
                    })
                    .and_then(|header| header[1].as_str())
                    .unwrap_or("");
                item["request"]["postData"] = json!({ "mimeType": mime, "text": body });
                item["request"]["bodySize"] = json!(body.len());
            }
            if let Some(to) = entry["redirect_url"].as_str() {
                item["response"]["redirectURL"] = json!(to);
            }
            item
        })
        .collect();
    json!({
        "log": {
            "version": "1.2",
            "creator": { "name": "Bitter Browser", "version": env!("CARGO_PKG_VERSION") },
            "pages": [],
            "entries": entries,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_become_har_entries() {
        let network = json!({ "requests": [
            {
                "id": 1, "method": "GET", "url": "https://a.example/x?q=1&r=b%20c", "status": 200,
                "mime": "text/html", "size": 120, "started_ms": 5, "duration_ms": 40,
                "request_headers": [["Accept", "*/*"]],
                "response_headers": [["Content-Type", "text/html"]],
            },
            { "id": 2, "method": "POST", "url": "nonsense", "status": 0, "mime": "", "size": 0,
              "started_ms": 9, "error": "refused" },
            { "id": 3, "method": "POST", "url": "https://a.example/f", "status": 200, "mime": "",
              "size": 0, "started_ms": 9, "request_body": "a=1",
              "request_headers": [["content-type", "application/x-www-form-urlencoded"]],
              "redirect_url": "https://a.example/done" },
        ] });
        let har = document(&network, "2026-12-06T12:00:00Z");
        let log = &har["log"];
        assert_eq!(log["version"], "1.2");
        assert_eq!(log["creator"]["name"], "Bitter Browser");
        let first = &log["entries"][0];
        assert_eq!(first["startedDateTime"], "2026-12-06T12:00:00Z");
        assert_eq!(first["time"], 40);
        assert_eq!(first["request"]["method"], "GET");
        assert_eq!(
            first["request"]["queryString"],
            json!([{ "name": "q", "value": "1" }, { "name": "r", "value": "b c" }])
        );
        assert_eq!(
            first["request"]["headers"],
            json!([{ "name": "Accept", "value": "*/*" }])
        );
        assert_eq!(first["response"]["status"], 200);
        assert_eq!(
            first["response"]["content"],
            json!({ "size": 120, "mimeType": "text/html" })
        );
        assert_eq!(first["timings"]["wait"], 40);
        let second = &log["entries"][1];
        assert_eq!(second["time"], 0);
        assert_eq!(second["timings"]["wait"], -1);
        assert_eq!(second["response"]["_error"], "refused");
        assert_eq!(second["request"]["queryString"], json!([]));
        assert!(second["request"].get("postData").is_none());
        assert_eq!(second["response"]["redirectURL"], "");
        let third = &log["entries"][2];
        assert_eq!(
            third["request"]["postData"],
            json!({ "mimeType": "application/x-www-form-urlencoded", "text": "a=1" })
        );
        assert_eq!(third["request"]["bodySize"], 3);
        assert_eq!(third["response"]["redirectURL"], "https://a.example/done");
        assert_eq!(document(&json!({}), "t")["log"]["entries"], json!([]));
    }
}
