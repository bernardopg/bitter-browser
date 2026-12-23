//! Read only the sheets that CSSOM refused in this document. Keep the bytes
//! in the inspection world and never put them in the page or its attributes.
use super::*;

const OPAQUE: &str = r#"(() => {
    const urls = new Set();
    let budget = 200000;
    function scan(sheet, depth) {
        if (!sheet || sheet.disabled || depth > 12 || --budget < 0) return;
        try {
            for (const rule of sheet.cssRules) {
                if (--budget < 0) break;
                if (rule instanceof CSSImportRule) scan(rule.styleSheet, depth+1);
            }
        } catch {
            if (sheet.href && urls.size < 128) urls.add(sheet.href);
        }
    }
    for (const sheet of document.styleSheets) {
        if (budget < 0) break;
        scan(sheet, 0);
    }
    return JSON.stringify([...urls]);
})()"#;

pub(super) async fn opaque(view: &TabView) -> Vec<(String, String)> {
    let mut sheets = Vec::new();
    let Ok(result) = view
        .web
        .evaluate_javascript_future(OPAQUE, Some(INSPECTION_WORLD), None)
        .await
    else {
        return sheets;
    };
    let Ok(urls) = serde_json::from_str::<Vec<String>>(&result.to_str()) else {
        return sheets;
    };
    let mut left = 4 * 1024 * 1024;
    for url in urls {
        let Some(resource) = view.stylesheets.find(&url) else {
            continue;
        };
        let Ok(bytes) = resource.data_future().await else {
            continue;
        };
        if bytes == [0]
            || bytes.len() > left
            || bytes.len() > crate::webview::agent_log::KEPT_BODY_BYTES
        {
            continue;
        }
        left -= bytes.len();
        if let Ok(css) = String::from_utf8(bytes) {
            sheets.push((url, css));
        }
    }
    sheets
}
