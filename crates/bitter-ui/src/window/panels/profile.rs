//! Summarize engine samples in memory. No raw heap or page data on disk.
use super::*;
use crate::i18n::tr;
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Profile {
    count: u64,
    cpu: f64,
    peak: f64,
    memory: BTreeMap<String, (u64, u64, u64)>,
    counts: BTreeMap<String, u64>,
    samples: Option<(u64, Vec<(u64, String)>)>,
    heap: String,
}
impl Profile {
    pub(super) fn update(&mut self, method: &str, p: &Value) {
        match method {
            "CPUProfiler.trackingUpdate" => {
                if let Some(v) = p["event"]["usage"].as_f64() {
                    self.count += 1;
                    self.cpu += v;
                    self.peak = self.peak.max(v);
                }
            }
            "Memory.trackingUpdate" => {
                for c in p["event"]["categories"].as_array().into_iter().flatten() {
                    if let (Some(name), Some(size)) = (c["type"].as_str(), c["size"].as_u64()) {
                        let row = self.memory.entry(name.to_owned()).or_insert((size, 0, 0));
                        row.1 = size;
                        row.2 = row.2.max(size);
                    }
                }
            }
            "ScriptProfiler.trackingComplete" => {
                let counts = &mut self.counts;
                let mut n = self.samples.as_ref().map_or(0, |(n, _)| *n);
                for trace in p["samples"]["stackTraces"].as_array().into_iter().flatten() {
                    if let Some(frame) = trace["stackFrames"].get(0) {
                        let mut key: String = format!(
                            "{}  {}:{}",
                            frame["name"].as_str().unwrap_or(""),
                            frame["url"].as_str().unwrap_or(""),
                            frame["line"]
                        )
                        .chars()
                        .take(512)
                        .collect();
                        // Retain only bounded aggregates, never the raw stacks.
                        if counts.len() >= 2048 && !counts.contains_key(&key) {
                            key = "…".to_owned();
                        }
                        *counts.entry(key).or_default() += 1;
                        n += 1;
                    }
                }
                let mut rows: Vec<_> = counts.iter().map(|(k, v)| (*v, k.clone())).collect();
                rows.sort_unstable_by(|a, b| b.cmp(a));
                rows.truncate(25);
                self.samples = Some((n, rows));
            }
            _ => {}
        }
    }
    pub(super) fn snapshot(&mut self, raw: &str) {
        self.heap = heap_summary(raw).unwrap_or_else(|| tr("Unsupported heap snapshot").to_owned());
    }
    pub(super) fn render(&self) -> String {
        let mut s = String::new();
        if self.count > 0 {
            let _ = writeln!(
                s,
                "CPU   {} {:.1}%    {} {:.1}%   ({} {})",
                tr("Mean"),
                self.cpu / self.count as f64,
                tr("Peak"),
                self.peak,
                self.count,
                tr("samples")
            );
        }
        if !self.memory.is_empty() {
            let _ = writeln!(
                s,
                "\n{} (MiB)      {} → {}     {}",
                tr("Memory"),
                tr("Start"),
                tr("Current"),
                tr("Peak")
            );
            for (name, (a, b, c)) in &self.memory {
                let _ = writeln!(
                    s,
                    "{name:12} {:8.2} → {:8.2} {:8.2}",
                    *a as f64 / 1048576.,
                    *b as f64 / 1048576.,
                    *c as f64 / 1048576.
                );
            }
        }
        if let Some((n, rows)) = &self.samples {
            let _ = writeln!(
                s,
                "\n{} · {n} {}",
                tr("JavaScript · self time"),
                tr("samples")
            );
            for (count, key) in rows {
                let _ = writeln!(
                    s,
                    "{:5.1}%  {count:5}  {key}",
                    100. * (*count as f64) / (*n as f64)
                );
            }
        }
        s.push_str(&self.heap);
        s
    }
}

fn heap_summary(raw: &str) -> Option<String> {
    let data: Value = serde_json::from_str(raw).ok()?;
    if data["version"] != 3 || data["type"] != "Inspector" {
        return None;
    }
    let names = data["nodeClassNames"].as_array()?;
    let mut totals = BTreeMap::new();
    let (nodes, remainder) = data["nodes"].as_array()?.as_chunks::<4>();
    if !remainder.is_empty() {
        return None;
    }
    for node in nodes.iter().skip(1) {
        let name = names.get(node[2].as_u64()? as usize)?.as_str()?;
        let row = totals.entry(name).or_insert((0u64, 0usize));
        row.0 = row.0.checked_add(node[1].as_u64()?)?;
        row.1 += 1;
    }
    let mut rows: Vec<_> = totals.into_iter().collect();
    rows.sort_unstable_by_key(|r| std::cmp::Reverse(r.1.0));
    let mut s = format!("\n{}\n", tr("JS heap · shallow bytes / objects"));
    for (name, (bytes, n)) in rows.into_iter().take(30) {
        let _ = writeln!(s, "{bytes:10} B  {n:7}  {name}");
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn samples_accumulate_across_intervals_without_retaining_unbounded_labels() {
        let mut profile = Profile::default();
        let batch = |name: String| json!({"samples":{"stackTraces":[{"stackFrames":[{"name":name,"url":"app.js","line":2}]}]}});
        for _ in 0..12 {
            profile.update("ScriptProfiler.trackingComplete", &batch("hot".into()));
        }
        let traces: Vec<_> = (0..3000)
            .map(|i| json!({"stackFrames":[{"name":i.to_string()}]}))
            .collect();
        profile.update(
            "ScriptProfiler.trackingComplete",
            &json!({"samples":{"stackTraces":traces}}),
        );
        assert_eq!(profile.counts.len(), 2049);
        assert_eq!(profile.counts["hot  app.js:2"], 12);
        assert_eq!(profile.counts["…"], 953);
        assert_eq!(profile.samples.as_ref().unwrap().0, 3012);
        assert_eq!(profile.counts.values().sum::<u64>(), 3012);
    }
    #[test]
    fn webkit_usage_is_already_a_percentage() {
        let mut profile = Profile::default();
        for usage in [32.5, 42.5] {
            profile.update(
                "CPUProfiler.trackingUpdate",
                &json!({"event":{"usage":usage}}),
            );
        }
        let text = profile.render();
        assert!(text.contains("37.5%") && text.contains("42.5%"));
        assert!(
            heap_summary(r#"{"version":3,"type":"Inspector","nodes":[1],"nodeClassNames":[]}"#)
                .is_none()
        );
    }
}
