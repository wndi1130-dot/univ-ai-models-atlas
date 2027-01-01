use atlas_sync::ssr::{render_llms_txt, render_models_js, render_ssr_into_html, SSR_ROWS_START};
use atlas_sync::{
    apply_bundle, atomic_write_bytes, atomic_write_utf8, inject_json_into_html, sync_atlas,
    validate_atlas, AdditionsBundle, ApiClient, AtlasError, Clock, GhApiRepo, HfApiModel,
    RawAtlasData,
};
use std::env;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

struct LiveApiClient {
    agent: ureq::Agent,
    gh_token: Option<String>,
}

impl LiveApiClient {
    fn new(gh_token: Option<String>) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(20))
            .timeout_write(Duration::from_secs(10))
            .user_agent("univ-ai-models-atlas-sync/0.2")
            .build();
        Self { agent, gh_token }
    }

    fn get_json_with_retry<T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
        auth_bearer: Option<&str>,
    ) -> Result<T, AtlasError> {
        let mut last_err: Option<AtlasError> = None;
        for attempt in 0..2 {
            let mut req = self.agent.get(url).set("Accept", "application/json");
            if let Some(tok) = auth_bearer {
                req = req.set("Authorization", &format!("Bearer {tok}"));
            }
            match req.call() {
                Ok(resp) => {
                    return resp
                        .into_json::<T>()
                        .map_err(|e| AtlasError::Json(format!("{url}: {e}")));
                }
                Err(ureq::Error::Status(code, resp)) => {
                    let msg = resp.status_text().to_string();
                    let err = AtlasError::Http {
                        url: url.to_string(),
                        status: Some(code),
                        message: msg,
                    };
                    if (code >= 500 || code == 429) && attempt == 0 {
                        std::thread::sleep(Duration::from_millis(800));
                        last_err = Some(err);
                        continue;
                    }
                    return Err(err);
                }
                Err(ureq::Error::Transport(t)) => {
                    let err = AtlasError::Http {
                        url: url.to_string(),
                        status: None,
                        message: t.to_string(),
                    };
                    if attempt == 0 {
                        std::thread::sleep(Duration::from_millis(600));
                        last_err = Some(err);
                        continue;
                    }
                    return Err(err);
                }
            }
        }
        Err(last_err.unwrap_or_else(|| AtlasError::Http {
            url: url.to_string(),
            status: None,
            message: "unknown error".to_string(),
        }))
    }
}

impl ApiClient for LiveApiClient {
    fn fetch_github_repo(&self, full_name: &str) -> Result<GhApiRepo, AtlasError> {
        let url = format!("https://api.github.com/repos/{full_name}");
        self.get_json_with_retry(&url, self.gh_token.as_deref())
    }

    fn fetch_hf_model(&self, model_id: &str) -> Result<HfApiModel, AtlasError> {
        let url = format!("https://huggingface.co/api/models/{model_id}?blobs=true");
        self.get_json_with_retry(&url, None)
    }
}

struct SystemDateClock {
    override_date: Option<String>,
}

impl Clock for SystemDateClock {
    fn today_iso(&self) -> String {
        if let Some(d) = &self.override_date {
            return d.clone();
        }
        // Civil date in UTC+9 (KST) from UNIX_EPOCH without extra date crate
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
            + 9 * 3600;
        let days = secs.div_euclid(86_400);
        let (y, m, d) = civil_from_days(days);
        format!("{y:04}-{m:02}-{d:02}")
    }
}

/// Howard Hinnant's civil-from-days algorithm (pure, lossless, no external crate).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

/// Removes `path`, treating `NotFound` as success (file was never created).
fn remove_if_present(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("remove_file {}: {e}", path.display())),
    }
}

/// Writes every `(path, content)` pair only after all contents were produced.
/// On any write failure, every touched file (including the one that failed) is
/// restored from its snapshot. Rollback failures are never swallowed: they are
/// collected and reported together with the original write error.
fn commit_all(writes: Vec<(PathBuf, String)>) -> Result<(), AtlasError> {
    // Snapshot originals (None = file did not exist yet) before touching disk.
    let mut originals: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::with_capacity(writes.len());
    for (path, _) in &writes {
        let prev = if path.exists() {
            Some(fs::read(path).map_err(|e| {
                AtlasError::Io(format!("preflight read failed {}: {e}", path.display()))
            })?)
        } else {
            None
        };
        originals.push((path.clone(), prev));
    }

    for (idx, (path, content)) in writes.iter().enumerate() {
        if let Err(write_err) = atomic_write_utf8(path, content) {
            // Restore from the failed index *down to 0* — the failed target may
            // already have been altered (e.g. moved to a `.bak` and lost), so it
            // must be rolled back too, not only the prior successful writes.
            let mut rollback_errs: Vec<String> = Vec::new();
            for (prev_path, prev_bytes) in originals[..=idx].iter().rev() {
                let result = match prev_bytes {
                    Some(b) => atomic_write_bytes(prev_path, b),
                    None => remove_if_present(prev_path).map_err(AtlasError::Io),
                };
                if let Err(re) = result {
                    rollback_errs.push(format!("{}: {re}", prev_path.display()));
                }
            }
            if rollback_errs.is_empty() {
                return Err(write_err);
            }
            return Err(AtlasError::Io(format!(
                "{write_err}; rollback failed for {} file(s): [{}]",
                rollback_errs.len(),
                rollback_errs.join("; ")
            )));
        }
    }
    Ok(())
}

fn run() -> Result<(), AtlasError> {
    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("help");

    let mut data_path = PathBuf::from("data/models.json");
    let mut base_path: Option<PathBuf> = None;
    let mut bundle_path: Option<PathBuf> = None;
    let mut html_path: Option<PathBuf> = None;
    let mut js_path: Option<PathBuf> = None;
    let mut llms_path: Option<PathBuf> = None;
    let mut date_override: Option<String> = None;

    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--data" => {
                if let Some(v) = args.get(i + 1) {
                    data_path = PathBuf::from(v);
                    i += 2;
                } else {
                    return Err(AtlasError::Io("--data requires a path".to_string()));
                }
            }
            "--base" => {
                if let Some(v) = args.get(i + 1) {
                    base_path = Some(PathBuf::from(v));
                    i += 2;
                } else {
                    return Err(AtlasError::Io("--base requires a path".to_string()));
                }
            }
            "--bundle" => {
                if let Some(v) = args.get(i + 1) {
                    bundle_path = Some(PathBuf::from(v));
                    i += 2;
                } else {
                    return Err(AtlasError::Io("--bundle requires a path".to_string()));
                }
            }
            "--html" => {
                if let Some(v) = args.get(i + 1) {
                    html_path = Some(PathBuf::from(v));
                    i += 2;
                } else {
                    return Err(AtlasError::Io("--html requires a path".to_string()));
                }
            }
            "--js" => {
                if let Some(v) = args.get(i + 1) {
                    js_path = Some(PathBuf::from(v));
                    i += 2;
                } else {
                    return Err(AtlasError::Io("--js requires a path".to_string()));
                }
            }
            "--llms" => {
                if let Some(v) = args.get(i + 1) {
                    llms_path = Some(PathBuf::from(v));
                    i += 2;
                } else {
                    return Err(AtlasError::Io("--llms requires a path".to_string()));
                }
            }
            "--date" => {
                if let Some(v) = args.get(i + 1) {
                    date_override = Some(v.clone());
                    i += 2;
                } else {
                    return Err(AtlasError::Io("--date requires YYYY-MM-DD".to_string()));
                }
            }
            other => {
                return Err(AtlasError::Io(format!("unknown argument: {other}")));
            }
        }
    }

    match cmd {
        "merge" => {
            let bp = base_path.ok_or_else(|| {
                AtlasError::Io("merge requires --base <original.json>".to_string())
            })?;
            let ap = bundle_path.ok_or_else(|| {
                AtlasError::Io("merge requires --bundle <additions.json>".to_string())
            })?;
            let raw_base = fs::read_to_string(&bp)
                .map_err(|e| AtlasError::Io(format!("{}: {e}", bp.display())))?;
            let raw_bundle = fs::read_to_string(&ap)
                .map_err(|e| AtlasError::Io(format!("{}: {e}", ap.display())))?;
            let mut atlas: RawAtlasData =
                serde_json::from_str(&raw_base).map_err(|e| AtlasError::Json(e.to_string()))?;
            let bundle: AdditionsBundle =
                serde_json::from_str(&raw_bundle).map_err(|e| AtlasError::Json(e.to_string()))?;
            let (patched, added) = apply_bundle(&mut atlas, &bundle)?;
            validate_atlas(&atlas)?;
            let pretty = serde_json::to_string_pretty(&atlas)
                .map_err(|e| AtlasError::Json(e.to_string()))?;
            atomic_write_utf8(&data_path, &pretty)?;
            println!(
                "merge complete: patched={} added={} total={} -> {}",
                patched,
                added,
                atlas.items.len(),
                data_path.display()
            );
            Ok(())
        }
        "sync" => {
            let raw = fs::read_to_string(&data_path)
                .map_err(|e| AtlasError::Io(format!("{}: {e}", data_path.display())))?;
            let mut atlas: RawAtlasData =
                serde_json::from_str(&raw).map_err(|e| AtlasError::Json(e.to_string()))?;

            let gh_token = env::var("GH_TOKEN")
                .ok()
                .or_else(|| env::var("GITHUB_TOKEN").ok())
                .filter(|t| !t.trim().is_empty());
            let client = LiveApiClient::new(gh_token);
            let clock = SystemDateClock {
                override_date: date_override,
            };

            let report = sync_atlas(&mut atlas, &client, &clock);
            if report.gh_ok == 0
                && report.hf_ok == 0
                && (!report.gh_err.is_empty() || !report.hf_err.is_empty())
            {
                for e in &report.gh_err {
                    eprintln!("  [GH WARN] {e}");
                }
                for e in &report.hf_err {
                    eprintln!("  [HF WARN] {e}");
                }
                return Err(AtlasError::Io(
                    "sync aborted: every network measurement failed; refusing to overwrite data/date"
                        .to_string(),
                ));
            }
            validate_atlas(&atlas)?;

            // Build all outputs in memory first; disk is untouched if any render fails.
            let pretty = serde_json::to_string_pretty(&atlas)
                .map_err(|e| AtlasError::Json(e.to_string()))?;
            let mut writes: Vec<(PathBuf, String)> = vec![(data_path.clone(), pretty)];

            if let Some(hp) = html_path {
                let html = fs::read_to_string(&hp)
                    .map_err(|e| AtlasError::Io(format!("{}: {e}", hp.display())))?;
                let updated = if html.contains(SSR_ROWS_START) {
                    render_ssr_into_html(&html, &atlas)?
                } else {
                    let compact = serde_json::to_string(&atlas)
                        .map_err(|e| AtlasError::Json(e.to_string()))?;
                    inject_json_into_html(&html, &compact)?
                };
                writes.push((hp, updated));
            }
            if let Some(jp) = js_path {
                writes.push((jp, render_models_js(&atlas)?));
            }
            if let Some(lp) = llms_path {
                writes.push((lp, render_llms_txt(&atlas)));
            }
            commit_all(writes)?;

            println!(
                "sync complete: {} items | gh_ok={} gh_err={} | hf_ok={} hf_err={} | measured={}",
                report.total_items,
                report.gh_ok,
                report.gh_err.len(),
                report.hf_ok,
                report.hf_err.len(),
                atlas.measured
            );
            for e in &report.gh_err {
                eprintln!("  [GH WARN] {e}");
            }
            for e in &report.hf_err {
                eprintln!("  [HF WARN] {e}");
            }
            Ok(())
        }
        "inject" => {
            let hp = html_path
                .ok_or_else(|| AtlasError::Io("inject requires --html <path>".to_string()))?;
            let raw = fs::read_to_string(&data_path)
                .map_err(|e| AtlasError::Io(format!("{}: {e}", data_path.display())))?;
            let atlas: RawAtlasData =
                serde_json::from_str(&raw).map_err(|e| AtlasError::Json(e.to_string()))?;
            validate_atlas(&atlas)?;

            let compact =
                serde_json::to_string(&atlas).map_err(|e| AtlasError::Json(e.to_string()))?;
            let html = fs::read_to_string(&hp)
                .map_err(|e| AtlasError::Io(format!("{}: {e}", hp.display())))?;
            let updated = inject_json_into_html(&html, &compact)?;
            atomic_write_utf8(&hp, &updated)?;
            println!(
                "inject complete: {} items -> {}",
                atlas.items.len(),
                hp.display()
            );
            Ok(())
        }
        "render" => {
            let hp = html_path
                .ok_or_else(|| AtlasError::Io("render requires --html <path>".to_string()))?;
            let raw = fs::read_to_string(&data_path)
                .map_err(|e| AtlasError::Io(format!("{}: {e}", data_path.display())))?;
            let atlas: RawAtlasData =
                serde_json::from_str(&raw).map_err(|e| AtlasError::Json(e.to_string()))?;
            validate_atlas(&atlas)?;

            let html = fs::read_to_string(&hp)
                .map_err(|e| AtlasError::Io(format!("{}: {e}", hp.display())))?;
            let updated = render_ssr_into_html(&html, &atlas)?;
            let mut writes: Vec<(PathBuf, String)> = vec![(hp.clone(), updated)];
            if let Some(jp) = js_path {
                writes.push((jp, render_models_js(&atlas)?));
            }
            if let Some(lp) = llms_path {
                writes.push((lp, render_llms_txt(&atlas)));
            }
            commit_all(writes)?;
            println!(
                "render complete: {} items SSR -> {}",
                atlas.items.len(),
                hp.display()
            );
            Ok(())
        }
        "validate" => {
            let raw = fs::read_to_string(&data_path)
                .map_err(|e| AtlasError::Io(format!("{}: {e}", data_path.display())))?;
            let atlas: RawAtlasData =
                serde_json::from_str(&raw).map_err(|e| AtlasError::Json(e.to_string()))?;
            validate_atlas(&atlas)?;
            println!(
                "validate OK: {} items, measured={}",
                atlas.items.len(),
                atlas.measured
            );
            Ok(())
        }
        _ => {
            println!("Usage: atlas-sync <sync|render|inject|validate> --data <models.json> [--html <index.html>] [--js <data/models.js>] [--llms <llms.txt>] [--date YYYY-MM-DD]");
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
