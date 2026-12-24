pub mod ssr;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::net::Ipv6Addr;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub const VALID_CATEGORIES: &[&str] = &[
    "시계열·표 데이터 예측",
    "금융·경제 예측",
    "날씨·기후·환경",
    "건강·의료 예측",
    "인간 행동·사회 시뮬레이션",
    "생명과학(단백질·DNA·세포)",
    "화학·신소재",
    "월드 모델·영상 예측",
    "AI 훈련 환경·시뮬레이터",
    "로봇 AI",
    "범용 AI 도구·경량화",
];

pub const VALID_ORG_TYPES: &[&str] = &["대학", "공공·비영리 연구소", "기업 연구소", "대학+기업"];

pub const ATLAS_START_MARKER: &str = "<script type=\"application/json\" id=\"atlas-data\">";
pub const ATLAS_END_MARKER: &str = "</script>";

#[derive(Debug)]
pub enum AtlasError {
    Io(String),
    Json(String),
    Http {
        url: String,
        status: Option<u16>,
        message: String,
    },
    Validation(Vec<String>),
    HtmlMarkerMissing,
}

impl fmt::Display for AtlasError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AtlasError::Io(m) => write!(f, "IO error: {m}"),
            AtlasError::Json(m) => write!(f, "JSON error: {m}"),
            AtlasError::Http {
                url,
                status,
                message,
            } => {
                write!(f, "HTTP error ({status:?}) for {url}: {message}")
            }
            AtlasError::Validation(errs) => {
                write!(
                    f,
                    "Validation failed ({} issues):\n- {}",
                    errs.len(),
                    errs.join("\n- ")
                )
            }
            AtlasError::HtmlMarkerMissing => {
                write!(f, "Could not locate atlas-data script tag in HTML")
            }
        }
    }
}

impl std::error::Error for AtlasError {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawModelItem {
    pub name: String,
    pub category: String,
    pub org: String,
    pub org_type: String,
    #[serde(rename = "use")]
    pub use_desc: String,
    pub is_mit: bool,
    pub featured: bool,
    pub is_new: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_in: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_in: Option<String>,
    #[serde(default)]
    pub released: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(rename = "ref", default)]
    pub ref_url: Option<String>,
    #[serde(default)]
    pub gh: Option<GhInfo>,
    #[serde(default)]
    pub params: Option<u64>,
    #[serde(default)]
    pub params_ko: Option<String>,
    #[serde(default)]
    pub params_src: Option<String>,
    #[serde(default)]
    pub weights_bytes: Option<u64>,
    #[serde(default)]
    pub weights: Option<String>,
    #[serde(default)]
    pub size_src: Option<String>,
    #[serde(default)]
    pub size_ref: Option<String>,
    #[serde(default)]
    pub repo_weights_total: Option<String>,
    #[serde(default)]
    pub n_ckpt: Option<u32>,
    #[serde(default)]
    pub pipeline: bool,
    #[serde(default)]
    pub variants: Vec<Variant>,
    #[serde(default)]
    pub variant_range: Option<String>,
    #[serde(default)]
    pub hf_downloads: Option<u64>,
    #[serde(default)]
    pub gated: bool,
    #[serde(default)]
    pub tier: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawAtlasData {
    pub items: Vec<RawModelItem>,
    pub measured: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prev_measured: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Present only when the last sync had partial network failures; absent means
    /// the measurement was complete. Backward-compatible (`serde(default)`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GhInfo {
    pub full_name: String,
    pub url: String,
    #[serde(default)]
    pub stars: Option<u64>,
    #[serde(default)]
    pub repo_kb: Option<u64>,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub pushed_at: Option<String>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub archived: bool,
    /// The repository answered 404 at the last sync, so nothing may link to it.
    /// Stars and dates stay as the last known values.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gone: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PatchSpec {
    pub match_name: String,
    #[serde(default)]
    pub new_name: Option<String>,
    #[serde(default)]
    pub updated_in: Option<String>,
    #[serde(default)]
    pub is_new: Option<bool>,
    #[serde(rename = "use", default)]
    pub use_desc: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(rename = "ref", default)]
    pub ref_url: Option<String>,
    #[serde(default)]
    pub clear_weights: bool,
    #[serde(default)]
    pub prepend_variants: Vec<Variant>,
    #[serde(default)]
    pub append_variants: Vec<Variant>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AdditionsBundle {
    #[serde(default)]
    pub patches: Vec<PatchSpec>,
    #[serde(default)]
    pub additions: Vec<RawModelItem>,
}

pub fn apply_bundle(
    data: &mut RawAtlasData,
    bundle: &AdditionsBundle,
) -> Result<(usize, usize), AtlasError> {
    let mut patched = 0usize;
    for p in &bundle.patches {
        let Some(it) = data.items.iter_mut().find(|x| x.name == p.match_name) else {
            return Err(AtlasError::Validation(vec![format!(
                "patch target not found: {}",
                p.match_name
            )]));
        };
        if let Some(nn) = &p.new_name {
            it.name = nn.clone();
        }
        if let Some(u) = &p.updated_in {
            it.updated_in = Some(u.clone());
        }
        if let Some(n) = p.is_new {
            it.is_new = n;
        }
        if let Some(ud) = &p.use_desc {
            it.use_desc = ud.clone();
        }
        if let Some(note) = &p.note {
            it.note = Some(note.clone());
        }
        if let Some(r) = &p.ref_url {
            it.ref_url = Some(r.clone());
        }
        if p.clear_weights {
            it.params = None;
            it.params_ko = None;
            it.params_src = None;
            it.weights_bytes = None;
            it.weights = None;
            it.size_src = None;
            it.size_ref = None;
            it.repo_weights_total = None;
            it.n_ckpt = None;
            it.pipeline = false;
            it.variants.clear();
            it.variant_range = None;
            it.hf_downloads = None;
            it.gated = false;
            it.tier = None;
        }
        if !p.prepend_variants.is_empty() {
            let mut next = p.prepend_variants.clone();
            next.append(&mut it.variants);
            it.variants = next;
        }
        if !p.append_variants.is_empty() {
            it.variants.extend(p.append_variants.clone());
        }
        dedup_variants(&mut it.variants);
        patched += 1;
    }

    let mut added = 0usize;
    let mut existing: HashSet<String> = data
        .items
        .iter()
        .map(|x| x.name.to_ascii_lowercase())
        .collect();
    for add in &bundle.additions {
        if existing.insert(add.name.to_ascii_lowercase()) {
            let mut cloned = add.clone();
            dedup_variants(&mut cloned.variants);
            data.items.push(cloned);
            added += 1;
        }
    }
    data.prev_measured = Some(data.measured.clone());
    data.version = Some("2026.11".to_string());
    Ok((patched, added))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Variant {
    pub id: String,
    pub url: String,
    #[serde(default)]
    pub params_ko: Option<String>,
    #[serde(default)]
    pub size: Option<String>,
    #[serde(default)]
    pub bytes: Option<u64>,
    #[serde(default)]
    pub gated: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhApiRepo {
    pub full_name: String,
    pub html_url: String,
    pub stargazers_count: u64,
    pub size: u64,
    pub license: Option<GhApiLicense>,
    pub pushed_at: Option<String>,
    pub created_at: Option<String>,
    #[serde(default)]
    pub archived: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhApiLicense {
    pub spdx_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HfApiModel {
    pub id: Option<String>,
    pub downloads: Option<u64>,
    #[serde(default)]
    pub gated: serde_json::Value,
    pub safetensors: Option<HfSafetensors>,
    #[serde(default)]
    pub siblings: Vec<HfSibling>,
    #[serde(rename = "createdAt")]
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HfSafetensors {
    pub total: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HfSibling {
    pub rfilename: String,
    pub size: Option<u64>,
    pub lfs: Option<HfLfs>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HfLfs {
    pub size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HfMeasurement {
    pub params: Option<u64>,
    pub weights_bytes: Option<u64>,
    pub repo_weights_total_bytes: Option<u64>,
    pub n_ckpt: Option<u32>,
    pub pipeline: bool,
    pub downloads: Option<u64>,
    pub gated: bool,
    pub created_date: Option<String>,
}

pub trait ApiClient {
    fn fetch_github_repo(&self, full_name: &str) -> Result<GhApiRepo, AtlasError>;
    fn fetch_hf_model(&self, model_id: &str) -> Result<HfApiModel, AtlasError>;
}

pub trait Clock {
    fn today_iso(&self) -> String;
}

/// Format byte count matching the original atlas conventions (decimal SI units).
pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return String::new();
    }
    if bytes >= 100_000_000_000 {
        let gb = (bytes as f64 / 1e9).round() as u64;
        format!("{} GB", format_with_commas(gb))
    } else if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else if bytes >= 1_000_000 {
        format!("{} MB", (bytes as f64 / 1e6).round() as u64)
    } else {
        format!("{} KB", (bytes as f64 / 1e3).round().max(1.0) as u64)
    }
}

/// Format parameter count into Korean units matching the original atlas (만 / 억).
pub fn format_params_ko(params: u64) -> String {
    if params == 0 {
        return String::new();
    }
    if params >= 1_000_000_000 {
        let eok = (params as f64 / 1e8).round() as u64;
        format!("{}억", format_with_commas(eok))
    } else if params >= 100_000_000 {
        let eok = params as f64 / 1e8;
        let s = format!("{eok:.1}");
        let trimmed = s.strip_suffix(".0").unwrap_or(&s);
        format!("{trimmed}억")
    } else if params >= 10_000 {
        let man = (params as f64 / 1e4).round() as u64;
        format!("{}만", format_with_commas(man))
    } else {
        format_with_commas(params)
    }
}

pub fn format_with_commas(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (idx, ch) in s.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

/// Hardware tier classification purely from checkpoint byte size (matching original methodology).
pub fn classify_tier(weights_bytes: Option<u64>) -> Option<String> {
    let b = weights_bytes?;
    if b == 0 {
        return None;
    }
    let label = if b <= 1_000_000_000 {
        "노트북 CPU"
    } else if b <= 6_000_000_000 {
        "8GB GPU"
    } else if b <= 20_000_000_000 {
        "24GB GPU"
    } else if b <= 70_000_000_000 {
        "80GB GPU 1장"
    } else {
        "GPU 여러 장"
    };
    Some(label.to_string())
}

pub fn is_gated_value(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Bool(b) => *b,
        serde_json::Value::String(s) => !s.is_empty() && !s.eq_ignore_ascii_case("false"),
        _ => false,
    }
}

fn is_weight_file(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    if lower.contains("optimizer")
        || lower.contains("scheduler")
        || lower.contains("rng_state")
        || lower.contains("training_args")
        || lower.contains("tokenizer")
        || lower.contains("vocab")
        || lower.contains("dataset")
        || lower.ends_with(".json")
        || lower.ends_with(".md")
        || lower.ends_with(".txt")
        || lower.ends_with(".py")
    {
        return false;
    }
    [
        ".safetensors",
        ".bin",
        ".pt",
        ".pth",
        ".ckpt",
        ".checkpoint",
        ".mdlus",
        ".onnx",
        ".gguf",
        ".npz",
        ".model",
        ".h5",
        ".pkl",
        ".tar",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
}

fn shard_group_key(path: &str) -> Option<String> {
    // Detect patterns like model-00001-of-00004.safetensors or diffusion_pytorch_model-00001-of-00003.safetensors
    let (prefix, rest) = path.rsplit_once("-of-")?;
    let (base, num) = prefix.rsplit_once('-')?;
    if num.len() >= 4 && num.chars().all(|c| c.is_ascii_digit()) {
        let ext = rest.split_once('.')?.1;
        return Some(format!("{base}.shard.{ext}"));
    }
    None
}

/// True for a `YYYY-MM-DD` prefix (exactly 10 chars, digits + dashes in place).
fn is_iso_date_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                true
            } else {
                c.is_ascii_digit()
            }
        })
}

/// Measure HF model weights & params deterministically from HF API response.
pub fn measure_hf_model(api: &HfApiModel) -> HfMeasurement {
    let params = api.safetensors.as_ref().and_then(|s| s.total);
    let gated = is_gated_value(&api.gated);
    let created_date = api
        .created_at
        .as_deref()
        .map(|s| s.chars().take(10).collect::<String>())
        .filter(|s| is_iso_date_prefix(s));

    let has_model_index = api
        .siblings
        .iter()
        .any(|s| s.rfilename == "model_index.json");

    let mut files: Vec<(&str, u64)> = api
        .siblings
        .iter()
        .filter_map(|s| {
            if !is_weight_file(&s.rfilename) {
                return None;
            }
            let sz = s.lfs.as_ref().and_then(|l| l.size).or(s.size)?;
            if sz == 0 {
                return None;
            }
            Some((s.rfilename.as_str(), sz))
        })
        .collect();

    if files.is_empty() {
        return HfMeasurement {
            params,
            weights_bytes: None,
            repo_weights_total_bytes: None,
            n_ckpt: None,
            pipeline: false,
            downloads: api.downloads,
            gated,
            created_date,
        };
    }

    // Prefer safetensors when a repo distributes duplicate .bin/.pt alongside .safetensors in same dir.
    let dirs_with_st: HashSet<&str> = files
        .iter()
        .filter(|(p, _)| p.to_ascii_lowercase().ends_with(".safetensors"))
        .map(|(p, _)| p.rsplit_once('/').map(|(d, _)| d).unwrap_or(""))
        .collect();

    files.retain(|(p, _)| {
        let lower = p.to_ascii_lowercase();
        let dir = p.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        !(dirs_with_st.contains(dir) && (lower.ends_with(".bin") || lower.ends_with(".pt")))
    });

    if has_model_index {
        // Diffusers-style pipeline: sum weights across component subdirs.
        let total: u64 = files.iter().map(|(_, sz)| *sz).sum();
        return HfMeasurement {
            params,
            weights_bytes: Some(total),
            repo_weights_total_bytes: None,
            n_ckpt: None,
            pipeline: true,
            downloads: api.downloads,
            gated,
            created_date,
        };
    }

    // Directories that contain a sharded index file (*.safetensors.index.json / *.bin.index.json)
    // represent a single sharded checkpoint regardless of shard filename numbering scheme.
    let indexed_st_dirs: HashSet<&str> = api
        .siblings
        .iter()
        .filter(|s| {
            s.rfilename
                .to_ascii_lowercase()
                .ends_with(".safetensors.index.json")
        })
        .map(|s| s.rfilename.rsplit_once('/').map(|(d, _)| d).unwrap_or(""))
        .collect();
    let indexed_bin_dirs: HashSet<&str> = api
        .siblings
        .iter()
        .filter(|s| {
            s.rfilename
                .to_ascii_lowercase()
                .ends_with(".bin.index.json")
        })
        .map(|s| s.rfilename.rsplit_once('/').map(|(d, _)| d).unwrap_or(""))
        .collect();

    // Group sharded checkpoints together; standalone checkpoints stay separate.
    let mut groups: BTreeMap<String, u64> = BTreeMap::new();
    for (p, sz) in &files {
        let lower = p.to_ascii_lowercase();
        let dir = p.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        let key = if indexed_st_dirs.contains(dir) && lower.ends_with(".safetensors") {
            format!("{dir}/indexed.safetensors")
        } else if indexed_bin_dirs.contains(dir) && lower.ends_with(".bin") {
            format!("{dir}/indexed.bin")
        } else {
            shard_group_key(p).unwrap_or_else(|| (*p).to_string())
        };
        *groups.entry(key).or_insert(0) += *sz;
    }

    let total_all: u64 = groups.values().sum();
    let max_group = groups.values().copied().max();
    let n_groups = groups.len() as u32;

    let (repo_weights_total_bytes, n_ckpt) = if n_groups > 1 {
        (Some(total_all), Some(n_groups))
    } else {
        (None, None)
    };

    HfMeasurement {
        params,
        weights_bytes: max_group,
        repo_weights_total_bytes,
        n_ckpt,
        pipeline: false,
        downloads: api.downloads,
        gated,
        created_date,
    }
}

pub fn apply_github_update(item: &mut RawModelItem, api: &GhApiRepo) {
    let lic = api
        .license
        .as_ref()
        .and_then(|l| l.spdx_id.clone())
        .filter(|s| !s.is_empty());
    item.gh = Some(GhInfo {
        full_name: api.full_name.clone(),
        url: api.html_url.clone(),
        stars: Some(api.stargazers_count),
        repo_kb: Some(api.size),
        license: lic,
        pushed_at: api.pushed_at.clone(),
        created_at: api.created_at.clone(),
        archived: api.archived,
        gone: false,
    });
}

pub fn dedup_variants(variants: &mut Vec<Variant>) {
    let mut seen = HashSet::new();
    variants.retain(|v| seen.insert(v.id.to_ascii_lowercase()));
}

pub fn recompute_variant_range(item: &mut RawModelItem) {
    let sizes: Vec<u64> = item
        .variants
        .iter()
        .filter_map(|v| v.bytes)
        .filter(|b| *b > 0)
        .collect();
    if sizes.len() >= 2 {
        let min_b = *sizes.iter().min().unwrap_or(&0);
        let max_b = *sizes.iter().max().unwrap_or(&0);
        if min_b != max_b {
            item.variant_range = Some(format!("{} ~ {}", format_bytes(min_b), format_bytes(max_b)));
            return;
        }
    }
    item.variant_range = None;
}

pub fn apply_hf_updates(item: &mut RawModelItem, measurements: &HashMap<String, HfMeasurement>) {
    dedup_variants(&mut item.variants);
    if item.variants.is_empty() {
        item.tier = classify_tier(item.weights_bytes);
        return;
    }

    let mut total_downloads: u64 = 0;
    let mut any_dl = false;
    let mut primary_meas: Option<&HfMeasurement> = None;

    for (idx, v) in item.variants.iter_mut().enumerate() {
        if let Some(m) = measurements.get(&v.id) {
            if let Some(p) = m.params {
                v.params_ko = Some(format_params_ko(p));
            }
            if let Some(b) = m.weights_bytes {
                v.bytes = Some(b);
                v.size = Some(format_bytes(b));
            }
            v.gated = m.gated;
            if let Some(dl) = m.downloads {
                total_downloads = total_downloads.saturating_add(dl);
                any_dl = true;
            }
            if idx == 0 {
                primary_meas = Some(m);
            }
        }
    }

    if any_dl {
        item.hf_downloads = Some(total_downloads);
    }

    if let Some(m) = primary_meas {
        item.gated = m.gated;
        if let Some(p) = m.params {
            item.params = Some(p);
            item.params_ko = Some(format_params_ko(p));
            item.params_src = Some("HF 메타데이터".to_string());
        }
        // Preserve official-doc override only if HF returned no weight files
        let keep_official =
            item.size_src.as_deref() == Some("공식 문서") && m.weights_bytes.is_none();
        if !keep_official {
            if let Some(b) = m.weights_bytes {
                item.weights_bytes = Some(b);
                item.weights = Some(format_bytes(b));
                item.size_src = Some("HF 실측".to_string());
                item.pipeline = m.pipeline;
                item.n_ckpt = m.n_ckpt;
                item.repo_weights_total = m.repo_weights_total_bytes.map(format_bytes);
            }
        }
    }

    recompute_variant_range(item);
    item.tier = classify_tier(item.weights_bytes);
}

/// Exact shared character filter for URL validation, matched verbatim in
/// `assets/atlas.js`: any ECMAScript `\s`, C0 controls (`U+0000..=U+001F`),
/// DEL/C1 controls (`U+007F..=U+009F`), BOM (`U+FEFF`), or angle bracket is
/// rejected. Kept as an explicit list rather than Rust's `.is_whitespace()` so
/// the two languages cannot drift (e.g. `\u{85}`/`\u{180e}` differ).
fn url_has_forbidden_char(u: &str) -> bool {
    u.chars().any(|c| {
        c.is_ascii_whitespace()
            || matches!(
                c,
                '\u{0000}'..='\u{001F}'
                    | '\u{007F}'..='\u{009F}'
                    | '\u{00A0}'
                    | '\u{1680}'
                    | '\u{2000}'..='\u{200A}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202F}'
                    | '\u{205F}'
                    | '\u{3000}'
                    | '\u{FEFF}'
                    | '<'
                    | '>'
            )
    })
}

/// Shared URL-authority contract, mirrored exactly by `safeUrl` in
/// `assets/atlas.js`:
/// 1. Only `http://`/`https://` (case-insensitive) is accepted; the character
///    filter `url_has_forbidden_char` already rejects `\s`, C0, DEL/C1, BOM,
///    `<`, `>`.
/// 2. The authority before `/`, `?`, `#` must be non-empty. An optional
///    `userinfo@` is stripped at the LAST `@`; the remaining host+port must be
///    non-empty.
/// 3. `[IPv6]` literals must parse as a real `Ipv6Addr` (WHATWG `new URL` in
///    JS), optionally followed by `:port`; stray `[`/`]` elsewhere is invalid.
/// 4. A raw `\` anywhere in the authority is rejected (WHATWG treats it as an
///    authority terminator). An unbracketed host rejects any `%`, the WHATWG
///    forbidden host code points `\`, `^`, `|`, a second colon, and raw
///    brackets. Unicode dot lookalikes (`U+3002`, `U+FF0E`, `U+FF61`) are
///    normalized to `.` before label inspection, and empty labels (a leading
///    dot or any `..`) are invalid. If the LAST dot label (after stripping ALL
///    trailing dots) looks numeric (ASCII digits, or a `0x`-prefixed hex run),
///    the host must be a strict canonical four-octet IPv4: no trailing dot,
///    each label `"0"` or `[1-9][0-9]{0,2}` and `<= 255`. Hence `999`,
///    `999.999.`, `999.999..`, `010.0.0.1.`, `0x7f000001`, and `example.123`
///    are all invalid while `127.0.0.1` and `example.org.` are valid.
/// 5. A port is `""` or decimal digits whose value is `0..=65535`.
///
/// Returns `false` for missing/empty hosts (`https://`, `https:///a`) and for
/// malformed bracketed hosts (`HTTPS://[ ]`, `https://[]`).
fn safe_authority(u: &str) -> bool {
    // Strip the scheme (caller already verified it case-insensitively).
    let scheme_len = if u
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
    {
        7
    } else if u
        .get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("https://"))
    {
        8
    } else {
        return false;
    };
    let rest = &u[scheme_len..];
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..auth_end];

    // A raw `\` anywhere in the authority is a WHATWG authority terminator, so
    // `new URL` never reaches the same host; reject identically in both impls.
    if authority.contains('\\') {
        return false;
    }

    // Drop userinfo: the *last* `@` separates credentials from the host.
    let host_port = match authority.rsplit_once('@') {
        Some((_user, host)) => host,
        None => authority,
    };

    if host_port.is_empty() {
        return false;
    }

    if let Some(after_open) = host_port.strip_prefix('[') {
        let close = match after_open.find(']') {
            Some(i) => i,
            None => return false, // unclosed `[`
        };
        let inner = &after_open[..close];
        if inner.is_empty() {
            return false;
        }
        // `%` is allowed only for a `%25`-escaped zone id, which `new URL`
        // rejects anyway; require a real IPv6 literal otherwise.
        if Ipv6Addr::from_str(inner).is_err() {
            return false;
        }
        // Anything after `]` must be an empty or numeric port.
        let after = &after_open[close + 1..];
        if let Some(port) = after.strip_prefix(':') {
            if !is_valid_port(port) {
                return false;
            }
        } else if !after.is_empty() {
            return false;
        }
        return true;
    }

    let (host, port) = match host_port.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (host_port, None),
    };
    // A second colon or an empty host (`https://:80`) is invalid. Raw `]`/`[`
    // cannot appear unbracketed in an authority.
    if host.is_empty() || host.contains(':') || host.contains(['[', ']']) {
        return false;
    }
    // Any `%` in an unbracketed host is invalid; no percent-decoding is applied,
    // so even a well-formed `%25`-escape is rejected (matching `new URL`).
    if host.contains('%') {
        return false;
    }
    // WHATWG forbidden host code points that `new URL` rejects in a special
    // scheme's host.
    if host.contains(['\\', '^', '|']) {
        return false;
    }
    // Normalize the Unicode dot lookalikes `U+3002`, `U+FF0E`, and `U+FF61` to
    // ASCII `.` before inspecting labels, then reject empty labels: a leading
    // dot or any `..` is invalid (`example.org..`, `example.123..`).
    let norm_host = host.replace(['\u{3002}', '\u{FF0E}', '\u{FF61}'], ".");
    if norm_host.starts_with('.') || norm_host.contains("..") {
        return false;
    }
    // Inspect the LAST dot label (ignoring ALL trailing dots): if it looks
    // numeric, the whole host must be a strict canonical IPv4 literal.
    // This rejects `999`, `999.999.`, `999.999..`, `010.0.0.1.`,
    // `0x7f000001`, and `example.123` while allowing `example.org.` and
    // `127.0.0.1`.
    let stripped = norm_host.trim_end_matches('.');
    if stripped.is_empty() {
        return false;
    }
    let last_label = stripped.rsplit('.').next().unwrap_or("");
    if looks_numeric_last_label(last_label) && !is_strict_ipv4(host) {
        return false;
    }
    if let Some(p) = port {
        if !is_valid_port(p) {
            return false;
        }
    }
    true
}

/// True when the last dot label looks numeric: either a non-empty ASCII-digit
/// run (`999`, `123`) or a `0x`-prefixed run of ASCII hex digits (`0x7f000001`,
/// `0x`). Such hosts must additionally satisfy `is_strict_ipv4`.
fn looks_numeric_last_label(label: &str) -> bool {
    if label.is_empty() {
        return false;
    }
    if label.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    let bytes = label.as_bytes();
    bytes.len() >= 2
        && bytes[..2].eq_ignore_ascii_case(b"0x")
        && bytes[2..].iter().all(|b| b.is_ascii_hexdigit())
}

/// Strict canonical four-octet decimal IPv4: exactly four labels, each `"0"` or
/// `[1-9][0-9]{0,2}` with a value `<= 255` (no leading zeros, no short forms,
/// no trailing dot).
fn is_strict_ipv4(host: &str) -> bool {
    if host.ends_with('.') {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() != 4 {
        return false;
    }
    labels.iter().all(|l| {
        if l.is_empty() || l.len() > 3 {
            return false;
        }
        if !l.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        if l.len() > 1 && l.starts_with('0') {
            return false;
        }
        l.parse::<u32>().map(|n| n <= 255).unwrap_or(false)
    })
}

/// Empty ports are dropped by WHATWG (`https://x:` == `https://x`); otherwise
/// require all-decimal digits whose value fits in `u16`.
fn is_valid_port(port: &str) -> bool {
    if port.is_empty() {
        return true;
    }
    if !port.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    port.parse::<u32>().map(|n| n <= 65_535).unwrap_or(false)
}

/// True only for absolute `http://`/`https://` URLs (case-insensitive scheme)
/// with a valid non-empty authority and no whitespace/control characters or
/// angle brackets. Mirrors `safeUrl()` in `assets/atlas.js`.
pub fn is_safe_http_url(u: &str) -> bool {
    !url_has_forbidden_char(u) && safe_authority(u)
}

fn check_url(label: &str, field: &str, url: &str, errs: &mut Vec<String>) {
    if !is_safe_http_url(url) {
        errs.push(format!("{label}: invalid {field} URL '{url}'"));
    }
}

/// Escapes characters that could break out of an external `<script>` payload.
/// Keeps `</` -> `<\\/` for the historical inline-data test while also blocking
/// HTML comment / script-opener breakouts.
pub fn escape_script_payload(s: &str) -> String {
    // Preserve the historical `</` -> `<\/` behavior first, then neutralize every
    // remaining `<` so no HTML parser can open a comment/tag inside the payload.
    let mut out = String::with_capacity(s.len() + 8);
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '<' {
            if chars.peek() == Some(&'/') {
                out.push_str("<\\/");
                chars.next();
            } else {
                out.push_str("\\u003c");
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// A magnitude parsed from a human-readable size/count string, together with
/// the scale of the displayed unit (used to derive a rounding tolerance).
struct ParsedMagnitude {
    magnitude: f64,
    unit: f64,
    /// Number of decimal places shown in the displayed token, used to size the
    /// rounding window (`"2 GB"` vs `"1.95 GB"`).
    decimals: u32,
    /// True when this number explicitly used an approximate prefix (`~`/`약`),
    /// which widens the tolerance relative to the exact value.
    is_approx: bool,
}

/// Strips a LEADING approximate prefix (`~` or `약 `) before any range split,
/// so `"~1.2 GB"` is an approximation of one value, not an empty leading range
/// endpoint. Only a prefix at the very start is consumed; genuine ranges such
/// as `"10 ~ 20 GB"` keep their internal separator.
fn strip_approx_prefix(t: &str) -> &str {
    let mut t = t.trim_start();
    loop {
        if let Some(rest) = t.strip_prefix('~') {
            t = rest.trim_start();
        } else if let Some(rest) = t.strip_prefix("약") {
            t = rest.trim_start();
        } else {
            break;
        }
    }
    t
}

/// Consumes a leading decimal number (commas allowed), returning the remaining
/// text, the parsed value, and how many decimal places were written.
fn split_leading_number(t: &str) -> Option<(&str, f64, u32)> {
    let t = t.trim_start();
    let mut end = 0usize;
    for (i, c) in t.char_indices() {
        if c.is_ascii_digit() || c == ',' || c == '.' {
            end = i + c.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        return None;
    }
    let token = &t[..end];
    let value: f64 = token.replace(',', "").parse().ok()?;
    let decimals = token
        .split_once('.')
        .map(|(_, frac)| frac.len() as u32)
        .unwrap_or(0);
    Some((t[end..].trim(), value, decimals))
}

/// Parses one or more `a ~ b` numbers plus their (exactly matched) unit,
/// propagating a lone unit across range endpoints. A leading `~`/`약` prefix is
/// removed first so it is never mistaken for the range separator.
///
/// `allow_unitless` distinguishes a unitless integer (e.g. `"5,000"` or
/// `"10 ~ 20"`, valid parameter counts) from a missing unit (weights must carry
/// KB/MB/GB/TB). Unknown trailing text always rejects the whole string.
fn parse_magnitude(
    raw: &str,
    lookup_unit: impl Fn(&str) -> Option<f64> + Copy,
    allow_unitless: bool,
) -> Option<Vec<ParsedMagnitude>> {
    let body = strip_approx_prefix(raw);
    if body.is_empty() {
        return None;
    }
    // A leading `~`/`약` was stripped iff the trimmed body is shorter than the
    // raw string trimmed of leading whitespace.
    let is_approx = body.len() != raw.trim_start().len();
    let mut parsed: Vec<(f64, Option<f64>, u32)> = Vec::new();
    for part in body.split('~') {
        let (rest, value, decimals) = split_leading_number(part)?;
        let unit = lookup_unit(rest);
        if unit.is_none() && !rest.is_empty() {
            return None; // leftover junk that is not a known unit
        }
        parsed.push((value, unit, decimals));
    }
    // A lone unit carries across every endpoint. Without any unit, only a
    // unitless-allowed (parameter) value may assume the implicit `1.0` scale.
    let fallback_unit = match parsed.iter().find_map(|(_, u, _)| *u) {
        Some(u) => u,
        None if allow_unitless => 1.0,
        None => return None,
    };
    Some(
        parsed
            .into_iter()
            .map(|(v, u, decimals)| {
                let unit = u.unwrap_or(fallback_unit);
                ParsedMagnitude {
                    magnitude: v * unit,
                    unit,
                    decimals,
                    is_approx,
                }
            })
            .collect(),
    )
}

fn weight_unit(rest: &str) -> Option<f64> {
    match rest.to_ascii_uppercase().as_str() {
        "TB" => Some(1e12),
        "GB" => Some(1e9),
        "MB" => Some(1e6),
        "KB" => Some(1e3),
        "B" => Some(1.0),
        _ => None,
    }
}

fn param_unit(rest: &str) -> Option<f64> {
    match rest {
        // A bare unitless integer (`"5,000"`) is handled by `parse_magnitude`'s
        // `allow_unitless` path, not here: `""` must stay `None` so the parser
        // can tell "explicitly unitless" from "unit present on another endpoint".
        "" => None,
        "만" => Some(1e4),
        "억" => Some(1e8),
        "조" => Some(1e12),
        "K" | "k" => Some(1e3),
        "M" | "m" => Some(1e6),
        "B" | "b" => Some(1e9),
        "T" | "t" => Some(1e12),
        _ => None,
    }
}

/// True when a parsed magnitude agrees with the exact numeric value within a
/// tolerance derived from the *displayed rounding precision*: the last shown
/// digit is worth `unit * 10^-decimals`, and half a step plus a small relative
/// floor covers legitimate `fmt_bytes`/`format_params_ko` rounding. A
/// non-positive displayed value never agrees (`"0 GB"`, `"0억"`).
fn magnitude_agrees(m: &ParsedMagnitude, exact: u64) -> bool {
    if m.magnitude <= 0.0 || exact == 0 {
        return false;
    }
    (m.magnitude - exact as f64).abs() <= rounding_tolerance(m, exact as f64)
}

/// Tolerance derived from the *displayed* rounding precision, kept separate from
/// any approximate relative leeway:
/// - an explicit `~`/`약` display allows ~15% (with a half-step floor);
/// - a unitless integer (`"5,000"`) must match exactly (0.55 in absolute
///   units), so `"5,000"` vs `5_700` fails;
/// - otherwise only half of the last displayed digit is allowed, so `"1.00 GB"`
///   vs `1.14 GB` fails while `"2.0 GB"` vs `1.95 GB` passes.
fn rounding_tolerance(m: &ParsedMagnitude, exact: f64) -> f64 {
    let unit_step = m.unit / 10f64.powi(m.decimals as i32);
    if m.is_approx {
        (0.15 * exact).max(0.55 * unit_step)
    } else if m.unit == 1.0 && m.decimals == 0 {
        0.55
    } else {
        0.55 * unit_step
    }
}

/// Accepts either a single approximate value that agrees, or a genuine range
/// (`a ~ b`) whose interval — widened by rounding tolerance — contains `exact`.
/// Any non-positive endpoint disqualifies the whole display string.
fn magnitudes_agree(parsed: &[ParsedMagnitude], exact: u64) -> bool {
    if exact == 0 || parsed.is_empty() || parsed.iter().any(|m| m.magnitude <= 0.0) {
        return false;
    }
    if parsed.len() == 1 {
        return magnitude_agrees(&parsed[0], exact);
    }
    let lo = parsed
        .iter()
        .map(|m| m.magnitude)
        .fold(f64::INFINITY, f64::min);
    let hi = parsed
        .iter()
        .map(|m| m.magnitude)
        .fold(f64::NEG_INFINITY, f64::max);
    let tol = parsed
        .iter()
        .map(|m| rounding_tolerance(m, exact as f64))
        .fold(0.0, f64::max);
    let e = exact as f64;
    e >= lo - tol && e <= hi + tol
}

pub fn validate_atlas(data: &RawAtlasData) -> Result<(), AtlasError> {
    let mut errs = Vec::new();
    if data.items.is_empty() {
        errs.push("items list is empty".to_string());
    }
    if data.measured.len() != 10 {
        errs.push(format!("invalid measured date: {}", data.measured));
    }

    let mut seen_names = HashSet::new();
    for (idx, it) in data.items.iter().enumerate() {
        let label = format!("#{} ({})", idx + 1, it.name);
        if it.name.trim().is_empty() {
            errs.push(format!("{label}: empty name"));
        }
        if !seen_names.insert(it.name.to_ascii_lowercase()) {
            errs.push(format!("{label}: duplicate model name"));
        }
        if !VALID_CATEGORIES.contains(&it.category.as_str()) {
            errs.push(format!("{label}: unknown category '{}'", it.category));
        }
        if !VALID_ORG_TYPES.contains(&it.org_type.as_str()) {
            errs.push(format!("{label}: unknown org_type '{}'", it.org_type));
        }
        if it.use_desc.trim().is_empty() {
            errs.push(format!("{label}: empty use description"));
        }
        if let Some(b) = it.weights_bytes {
            let expected_tier = classify_tier(Some(b));
            if it.tier != expected_tier {
                errs.push(format!(
                    "{label}: tier mismatch (got {:?}, expected {:?} for {} bytes)",
                    it.tier, expected_tier, b
                ));
            }
        }
        if let Some(u) = it.ref_url.as_deref() {
            check_url(&label, "ref", u, &mut errs);
        }
        if let Some(u) = it.size_ref.as_deref() {
            check_url(&label, "size_ref", u, &mut errs);
        }
        if let Some(g) = it.gh.as_ref() {
            check_url(&label, "gh.url", &g.url, &mut errs);
        }
        if (it.weights_bytes.is_none()) != (it.weights.is_none()) {
            errs.push(format!(
                "{label}: weights_bytes and weights must both be set or both empty"
            ));
        }
        if (it.params.is_none()) != (it.params_ko.is_none()) {
            errs.push(format!(
                "{label}: params and params_ko must both be set or both empty"
            ));
        }
        // Numeric fields may never be zero (a zero would pass the "Some" presence
        // check yet be meaningless), and their display strings must be non-blank.
        if it.weights_bytes == Some(0) {
            errs.push(format!("{label}: weights_bytes must not be 0"));
        }
        if it.params == Some(0) {
            errs.push(format!("{label}: params must not be 0"));
        }
        if it.weights.as_deref().is_some_and(|s| s.trim().is_empty()) {
            errs.push(format!("{label}: weights must not be blank"));
        }
        if it.params_ko.as_deref().is_some_and(|s| s.trim().is_empty()) {
            errs.push(format!("{label}: params_ko must not be blank"));
        }
        // Cross-check the displayed text against the exact numeric value so an
        // entry cannot claim `1_000_000_000` bytes and "999 GB" at once.
        if let (Some(bytes), Some(text)) = (it.weights_bytes, it.weights.as_deref()) {
            match parse_magnitude(text, weight_unit, false) {
                Some(parsed) if magnitudes_agree(&parsed, bytes) => {}
                Some(parsed) => errs.push(format!(
                    "{label}: weights '{text}' ({}) diverges from weights_bytes {bytes}",
                    parsed
                        .iter()
                        .map(|m| format!("{:.3e}", m.magnitude))
                        .collect::<Vec<_>>()
                        .join(" ~ ")
                )),
                None => errs.push(format!(
                    "{label}: weights '{text}' has no parseable unit (expected KB/MB/GB/TB)"
                )),
            }
        }
        if let (Some(params), Some(text)) = (it.params, it.params_ko.as_deref()) {
            match parse_magnitude(text, param_unit, true) {
                Some(parsed) if magnitudes_agree(&parsed, params) => {}
                Some(parsed) => errs.push(format!(
                    "{label}: params_ko '{text}' ({}) diverges from params {params}",
                    parsed
                        .iter()
                        .map(|m| format!("{:.3e}", m.magnitude))
                        .collect::<Vec<_>>()
                        .join(" ~ ")
                )),
                None => errs.push(format!(
                    "{label}: params_ko '{text}' has no parseable unit (expected 만/억/조/K/M/B/T)"
                )),
            }
        }
        let mut v_seen = HashSet::new();
        for v in &it.variants {
            if !v_seen.insert(v.id.to_ascii_lowercase()) {
                errs.push(format!("{label}: duplicate variant '{}'", v.id));
            }
            check_url(&label, "variant.url", &v.url, &mut errs);
        }
    }

    if errs.is_empty() {
        Ok(())
    } else {
        Err(AtlasError::Validation(errs))
    }
}

/// Inject minified JSON safely into HTML's `<script type="application/json" id="atlas-data">...</script>`.
pub fn inject_json_into_html(html: &str, json_str: &str) -> Result<String, AtlasError> {
    let start = html
        .find(ATLAS_START_MARKER)
        .ok_or(AtlasError::HtmlMarkerMissing)?;
    let content_start = start + ATLAS_START_MARKER.len();
    let rel_end = html[content_start..]
        .find(ATLAS_END_MARKER)
        .ok_or(AtlasError::HtmlMarkerMissing)?;
    let content_end = content_start + rel_end;

    // Prevent `</script>` / HTML comment breakouts inside JSON payload.
    let safe_json = escape_script_payload(json_str);

    let mut out = String::with_capacity(html.len() + safe_json.len());
    out.push_str(&html[..content_start]);
    out.push_str(&safe_json);
    out.push_str(&html[content_end..]);
    Ok(out)
}

/// Monotonic + time/jitter-derived suffix so concurrent writers never collide
/// on the sibling `.tmp`/`.bak` names.
fn unique_suffix() -> String {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}.{}.{}", std::process::id(), nanos, seq)
}

/// Atomically write arbitrary bytes by writing a sibling `.tmp` and renaming it
/// into place. On Windows a rename over an existing file can fail, so the
/// destination is first moved to a `.bak`, and if the final swap fails the
/// restore error is surfaced alongside the swap error instead of being ignored.
pub fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> Result<(), AtlasError> {
    let parent = path
        .parent()
        .ok_or_else(|| AtlasError::Io(format!("path has no parent: {}", path.display())))?;
    fs::create_dir_all(parent).map_err(|e| AtlasError::Io(e.to_string()))?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AtlasError::Io(format!("invalid file name: {}", path.display())))?;
    let suffix = unique_suffix();
    let tmp_path: PathBuf = parent.join(format!(".{file_name}.{suffix}.tmp"));

    fs::write(&tmp_path, bytes).map_err(|e| AtlasError::Io(e.to_string()))?;

    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        if path.exists() {
            let backup = parent.join(format!(".{file_name}.{suffix}.bak"));
            if let Err(bak_err) = fs::rename(path, &backup) {
                let _ = fs::remove_file(&tmp_path);
                return Err(AtlasError::Io(format!(
                    "atomic swap backup failed ({rename_err}): {bak_err}"
                )));
            }
            if let Err(swap_err) = fs::rename(&tmp_path, path) {
                let _ = fs::remove_file(&tmp_path);
                // The destination was moved to `backup`; any failure to put it
                // back means the caller's file is *missing*, so this must not
                // be swallowed. Report both failures.
                return match fs::rename(&backup, path) {
                    Ok(()) => Err(AtlasError::Io(format!("atomic swap failed: {swap_err}"))),
                    Err(restore_err) => Err(AtlasError::Io(format!(
                        "atomic swap failed: {swap_err}; AND restore from backup {} failed: {restore_err}",
                        backup.display()
                    ))),
                };
            }
            let _ = fs::remove_file(&backup);
        } else {
            let _ = fs::remove_file(&tmp_path);
            return Err(AtlasError::Io(format!("rename failed: {rename_err}")));
        }
    }
    Ok(())
}

/// Atomically write UTF-8 file by writing sibling `.tmp` and renaming into place ([E16]⑤).
pub fn atomic_write_utf8(path: &Path, content: &str) -> Result<(), AtlasError> {
    atomic_write_bytes(path, content.as_bytes())
}

pub struct SyncReport {
    pub total_items: usize,
    pub gh_ok: usize,
    pub gh_err: Vec<String>,
    pub hf_ok: usize,
    pub hf_err: Vec<String>,
}

fn is_not_found(e: &AtlasError) -> bool {
    matches!(
        e,
        AtlasError::Http {
            status: Some(404),
            ..
        }
    )
}

/// Sync all items against GitHub & Hugging Face APIs using injected `ApiClient` & `Clock`.
pub fn sync_atlas(
    data: &mut RawAtlasData,
    client: &dyn ApiClient,
    clock: &dyn Clock,
) -> SyncReport {
    let mut gh_cache: HashMap<String, Result<GhApiRepo, (bool, String)>> = HashMap::new();
    let mut hf_cache: HashMap<String, Result<HfMeasurement, String>> = HashMap::new();
    let mut gh_ok = 0usize;
    let mut gh_err = Vec::new();
    let mut hf_ok = 0usize;
    let mut hf_err = Vec::new();

    for item in &mut data.items {
        if let Some(gh) = item.gh.clone() {
            let key = gh.full_name.to_ascii_lowercase();
            let res = gh_cache.entry(key).or_insert_with(|| {
                client
                    .fetch_github_repo(&gh.full_name)
                    .map_err(|e| (is_not_found(&e), e.to_string()))
            });
            match res {
                Ok(api_repo) => {
                    apply_github_update(item, api_repo);
                    gh_ok += 1;
                }
                Err((not_found, msg)) => {
                    // Only a definite 404 closes the link. A rate limit or a
                    // network failure says nothing about the repository.
                    if let Some(g) = item.gh.as_mut().filter(|_| *not_found) {
                        g.gone = true;
                    }
                    gh_err.push(format!("{} ({}): {}", item.name, gh.full_name, msg));
                }
            }
        }

        dedup_variants(&mut item.variants);
        let mut item_meas: HashMap<String, HfMeasurement> = HashMap::new();
        for v in &item.variants {
            let key = v.id.clone();
            let res = hf_cache.entry(key.clone()).or_insert_with(|| {
                client
                    .fetch_hf_model(&v.id)
                    .map(|m| measure_hf_model(&m))
                    .map_err(|e| e.to_string())
            });
            match res {
                Ok(m) => {
                    item_meas.insert(v.id.clone(), m.clone());
                    hf_ok += 1;
                }
                Err(msg) => {
                    hf_err.push(format!("{} ({}): {}", item.name, v.id, msg));
                }
            }
        }
        apply_hf_updates(item, &item_meas);
    }

    // Only stamp a fresh measurement date when at least one network probe truly
    // succeeded. A 100%-failure run *and* a 0-target run must both keep the
    // previous date, otherwise an empty dataset would look freshly measured.
    if gh_ok > 0 || hf_ok > 0 {
        data.measured = clock.today_iso();
    }

    // Record an accurate, machine-readable status: a partial failure must never
    // render as "전수 재실측" (full re-measurement) downstream.
    let partial_failed = !gh_err.is_empty() || !hf_err.is_empty();
    let zero_targets = gh_ok == 0 && hf_ok == 0 && !partial_failed;
    data.sync_note = if partial_failed {
        Some(format!(
            "부분 실패: GH 오류 {}건 · HF 오류 {}건",
            gh_err.len(),
            hf_err.len()
        ))
    } else if zero_targets {
        // No network probe actually ran, so this is not a full re-measurement.
        // Preserve any prior *non-blank* note; a blank/whitespace note is
        // treated as absent so downstream never renders an empty "()" suffix.
        data.sync_note
            .take()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| Some("0건 실측: 네트워크 조회 대상 없음 (직전 실측값 유지)".to_string()))
    } else {
        None
    };

    SyncReport {
        total_items: data.items.len(),
        gh_ok,
        gh_err,
        hf_ok,
        hf_err,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeClock(&'static str);
    impl Clock for FakeClock {
        fn today_iso(&self) -> String {
            self.0.to_string()
        }
    }

    struct FakeApi {
        gh: HashMap<String, GhApiRepo>,
        hf: HashMap<String, HfApiModel>,
    }

    impl ApiClient for FakeApi {
        fn fetch_github_repo(&self, full_name: &str) -> Result<GhApiRepo, AtlasError> {
            self.gh
                .get(&full_name.to_ascii_lowercase())
                .cloned()
                .ok_or_else(|| AtlasError::Http {
                    url: format!("https://api.github.com/repos/{full_name}"),
                    status: Some(404),
                    message: "not found".to_string(),
                })
        }

        fn fetch_hf_model(&self, model_id: &str) -> Result<HfApiModel, AtlasError> {
            self.hf
                .get(model_id)
                .cloned()
                .ok_or_else(|| AtlasError::Http {
                    url: format!("https://huggingface.co/api/models/{model_id}"),
                    status: Some(404),
                    message: "not found".to_string(),
                })
        }
    }

    #[test]
    fn only_a_definite_404_counts_as_gone() {
        let http = |status| AtlasError::Http {
            url: String::new(),
            status,
            message: String::new(),
        };
        assert!(is_not_found(&http(Some(404))));
        for status in [None, Some(403), Some(429), Some(500), Some(503)] {
            assert!(!is_not_found(&http(status)), "{status:?}");
        }
        assert!(!is_not_found(&AtlasError::Io("timeout".to_string())));
    }

    #[test]
    fn formats_bytes_and_params_boundaries() {
        assert_eq!(format_bytes(0), "");
        assert_eq!(format_bytes(207_000), "207 KB");
        assert_eq!(format_bytes(477_930_472), "478 MB");
        assert_eq!(format_bytes(5_096_147_215), "5.1 GB");
        assert_eq!(format_bytes(141_000_000_000), "141 GB");

        assert_eq!(format_params_ko(0), "");
        assert_eq!(format_params_ko(50_000), "5만");
        assert_eq!(format_params_ko(805_280), "81만");
        assert_eq!(format_params_ko(11_387_208), "1,139만");
        assert_eq!(format_params_ko(102_311_008), "1억");
        assert_eq!(format_params_ko(119_477_664), "1.2억");
        assert_eq!(format_params_ko(321_300_000_000), "3,213억");
    }

    #[test]
    fn classifies_hardware_tiers_at_exact_boundaries() {
        assert_eq!(classify_tier(None), None);
        assert_eq!(classify_tier(Some(0)), None);
        assert_eq!(
            classify_tier(Some(1_000_000_000)).as_deref(),
            Some("노트북 CPU")
        );
        assert_eq!(
            classify_tier(Some(1_000_000_001)).as_deref(),
            Some("8GB GPU")
        );
        assert_eq!(
            classify_tier(Some(6_000_000_000)).as_deref(),
            Some("8GB GPU")
        );
        assert_eq!(
            classify_tier(Some(6_000_000_001)).as_deref(),
            Some("24GB GPU")
        );
        assert_eq!(
            classify_tier(Some(20_000_000_000)).as_deref(),
            Some("24GB GPU")
        );
        assert_eq!(
            classify_tier(Some(20_000_000_001)).as_deref(),
            Some("80GB GPU 1장")
        );
        assert_eq!(
            classify_tier(Some(70_000_000_000)).as_deref(),
            Some("80GB GPU 1장")
        );
        assert_eq!(
            classify_tier(Some(70_000_000_001)).as_deref(),
            Some("GPU 여러 장")
        );
    }

    #[test]
    fn measures_sharded_and_pipeline_hf_models() {
        let sharded = HfApiModel {
            id: Some("org/model".to_string()),
            downloads: Some(1234),
            gated: serde_json::Value::Bool(false),
            safetensors: Some(HfSafetensors {
                total: Some(7_000_000_000),
            }),
            created_at: Some("2026-11-12T00:00:00Z".to_string()),
            siblings: vec![
                HfSibling {
                    rfilename: "model-00001-of-00002.safetensors".to_string(),
                    size: None,
                    lfs: Some(HfLfs {
                        size: Some(4_500_000_000),
                    }),
                },
                HfSibling {
                    rfilename: "model-00002-of-00002.safetensors".to_string(),
                    size: None,
                    lfs: Some(HfLfs {
                        size: Some(4_500_000_000),
                    }),
                },
                // Duplicate .bin in same dir must be ignored
                HfSibling {
                    rfilename: "pytorch_model.bin".to_string(),
                    size: Some(9_000_000_000),
                    lfs: None,
                },
            ],
        };
        let m = measure_hf_model(&sharded);
        assert_eq!(m.weights_bytes, Some(9_000_000_000));
        assert_eq!(m.n_ckpt, None);
        assert!(!m.pipeline);
        assert_eq!(m.params, Some(7_000_000_000));

        let pipe = HfApiModel {
            id: Some("org/pipe".to_string()),
            downloads: Some(50),
            gated: serde_json::Value::String("auto".to_string()),
            safetensors: None,
            created_at: None,
            siblings: vec![
                HfSibling {
                    rfilename: "model_index.json".to_string(),
                    size: Some(100),
                    lfs: None,
                },
                HfSibling {
                    rfilename: "transformer/model.safetensors".to_string(),
                    size: Some(10_000_000_000),
                    lfs: None,
                },
                HfSibling {
                    rfilename: "vae/model.safetensors".to_string(),
                    size: Some(500_000_000),
                    lfs: None,
                },
            ],
        };
        let pm = measure_hf_model(&pipe);
        assert!(pm.pipeline);
        assert!(pm.gated);
        assert_eq!(pm.weights_bytes, Some(10_500_000_000));
    }

    #[test]
    fn sync_handles_failures_and_updates_valid_entries() {
        let mut atlas = RawAtlasData {
            measured: "2026-09-11".to_string(),
            prev_measured: Some("2026-09-11".to_string()),
            version: Some("2026.11".to_string()),
            items: vec![
                RawModelItem {
                    name: "TestModel".to_string(),
                    category: "로봇 AI".to_string(),
                    org: "MIT Han Lab".to_string(),
                    org_type: "대학".to_string(),
                    use_desc: "테스트 로봇 모델".to_string(),
                    is_mit: true,
                    featured: true,
                    is_new: true,
                    added_in: Some("2026-11".to_string()),
                    updated_in: None,
                    released: None,
                    note: None,
                    ref_url: None,
                    gh: Some(GhInfo {
                        full_name: "mit-han-lab/pear".to_string(),
                        url: "https://github.com/mit-han-lab/pear".to_string(),
                        stars: Some(1),
                        repo_kb: Some(1),
                        license: None,
                        pushed_at: None,
                        created_at: None,
                        archived: false,
                        gone: false,
                    }),
                    params: None,
                    params_ko: None,
                    params_src: None,
                    weights_bytes: None,
                    weights: None,
                    size_src: None,
                    size_ref: None,
                    repo_weights_total: None,
                    n_ckpt: None,
                    pipeline: false,
                    variants: vec![
                        Variant {
                            id: "mit-han-lab/pear-27b".to_string(),
                            url: "https://huggingface.co/mit-han-lab/pear-27b".to_string(),
                            params_ko: None,
                            size: None,
                            bytes: None,
                            gated: false,
                        },
                        // Duplicate variant should be stripped
                        Variant {
                            id: "mit-han-lab/pear-27b".to_string(),
                            url: "https://huggingface.co/mit-han-lab/pear-27b".to_string(),
                            params_ko: None,
                            size: None,
                            bytes: None,
                            gated: false,
                        },
                    ],
                    variant_range: None,
                    hf_downloads: None,
                    gated: false,
                    tier: None,
                },
                RawModelItem {
                    name: "BrokenRemote".to_string(),
                    category: "로봇 AI".to_string(),
                    org: "Test".to_string(),
                    org_type: "대학".to_string(),
                    use_desc: "404 실패 경로 시험".to_string(),
                    is_mit: false,
                    featured: false,
                    is_new: false,
                    added_in: None,
                    updated_in: None,
                    released: None,
                    note: None,
                    ref_url: None,
                    gh: Some(GhInfo {
                        full_name: "nope/missing".to_string(),
                        url: "https://github.com/nope/missing".to_string(),
                        stars: Some(99),
                        repo_kb: Some(10),
                        license: Some("MIT".to_string()),
                        pushed_at: None,
                        created_at: None,
                        archived: false,
                        gone: false,
                    }),
                    params: None,
                    params_ko: None,
                    params_src: None,
                    weights_bytes: Some(500_000_000),
                    weights: Some("500 MB".to_string()),
                    size_src: Some("공식 문서".to_string()),
                    size_ref: None,
                    repo_weights_total: None,
                    n_ckpt: None,
                    pipeline: false,
                    variants: vec![],
                    variant_range: None,
                    hf_downloads: None,
                    gated: false,
                    tier: Some("노트북 CPU".to_string()),
                },
            ],
            sync_note: None,
        };

        let mut gh_map = HashMap::new();
        gh_map.insert(
            "mit-han-lab/pear".to_string(),
            GhApiRepo {
                full_name: "mit-han-lab/pear".to_string(),
                html_url: "https://github.com/mit-han-lab/pear".to_string(),
                stargazers_count: 931,
                size: 4200,
                license: Some(GhApiLicense {
                    spdx_id: Some("Apache-2.0".to_string()),
                }),
                pushed_at: Some("2026-11-28T00:00:00Z".to_string()),
                created_at: Some("2026-11-13T00:00:00Z".to_string()),
                archived: false,
            },
        );
        let mut hf_map = HashMap::new();
        hf_map.insert(
            "mit-han-lab/pear-27b".to_string(),
            HfApiModel {
                id: Some("mit-han-lab/pear-27b".to_string()),
                downloads: Some(2000),
                gated: serde_json::Value::Bool(false),
                safetensors: Some(HfSafetensors {
                    total: Some(27_356_728_560),
                }),
                created_at: Some("2026-11-12T00:00:00Z".to_string()),
                siblings: vec![HfSibling {
                    rfilename: "model.safetensors".to_string(),
                    size: None,
                    lfs: Some(HfLfs {
                        size: Some(54_700_000_000),
                    }),
                }],
            },
        );

        let api = FakeApi {
            gh: gh_map,
            hf: hf_map,
        };
        let report = sync_atlas(&mut atlas, &api, &FakeClock("2026-11-29"));
        assert_eq!(report.gh_ok, 1);
        assert_eq!(report.gh_err.len(), 1);
        assert_eq!(report.hf_ok, 1);
        assert_eq!(atlas.measured, "2026-11-29");
        assert_eq!(atlas.items[0].variants.len(), 1);
        assert_eq!(atlas.items[0].tier.as_deref(), Some("80GB GPU 1장"));
        assert_eq!(atlas.items[0].params_ko.as_deref(), Some("274억"));
        // Failed item keeps its existing fallback stars and official doc weights
        assert_eq!(atlas.items[1].gh.as_ref().and_then(|g| g.stars), Some(99));
        // ...but a definite 404 closes its link, and only its link.
        assert!(atlas.items[1].gh.as_ref().unwrap().gone);
        assert!(!atlas.items[0].gh.as_ref().unwrap().gone);
        assert!(validate_atlas(&atlas).is_ok());
    }

    #[test]
    fn html_injection_and_korean_path_atomic_write() {
        let html =
            "<html><script type=\"application/json\" id=\"atlas-data\">{\"old\":1}</script></html>";
        let injected = inject_json_into_html(html, "{\"a\":\"</script>\"}").unwrap();
        assert!(injected.contains("<\\/script>"));
        assert!(!injected.contains("\"old\""));

        let missing = inject_json_into_html("<html></html>", "{}");
        assert!(matches!(missing, Err(AtlasError::HtmlMarkerMissing)));

        let dir = std::env::temp_dir().join("atlas sync 한글 경로 시험");
        let target = dir.join("도감 테스트.json");
        atomic_write_utf8(&target, "{\"ok\":true}").unwrap();
        atomic_write_utf8(&target, "{\"ok\":2}").unwrap();
        let read_back = fs::read_to_string(&target).unwrap();
        assert_eq!(read_back, "{\"ok\":2}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validation_catches_bad_category_and_empty_items() {
        let empty = RawAtlasData {
            items: vec![],
            measured: "bad".to_string(),
            prev_measured: None,
            version: None,
            sync_note: None,
        };
        assert!(matches!(
            validate_atlas(&empty),
            Err(AtlasError::Validation(_))
        ));
    }

    fn sample_item(name: &str) -> RawModelItem {
        RawModelItem {
            name: name.to_string(),
            category: "로봇 AI".to_string(),
            org: "Test Lab".to_string(),
            org_type: "대학".to_string(),
            use_desc: "테스트".to_string(),
            is_mit: false,
            featured: false,
            is_new: false,
            added_in: None,
            updated_in: None,
            released: None,
            note: None,
            ref_url: Some("https://example.org/paper".to_string()),
            gh: Some(GhInfo {
                full_name: "test/repo".to_string(),
                url: "https://github.com/test/repo".to_string(),
                stars: Some(1),
                repo_kb: Some(1),
                license: None,
                pushed_at: None,
                created_at: None,
                archived: false,
                gone: false,
            }),
            params: None,
            params_ko: None,
            params_src: None,
            weights_bytes: None,
            weights: None,
            size_src: None,
            size_ref: None,
            repo_weights_total: None,
            n_ckpt: None,
            pipeline: false,
            variants: vec![Variant {
                id: "test/repo-v1".to_string(),
                url: "https://huggingface.co/test/repo-v1".to_string(),
                params_ko: None,
                size: None,
                bytes: None,
                gated: false,
            }],
            variant_range: None,
            hf_downloads: None,
            gated: false,
            tier: None,
        }
    }

    fn atlas_of(items: Vec<RawModelItem>) -> RawAtlasData {
        RawAtlasData {
            items,
            measured: "2026-11-29".to_string(),
            prev_measured: None,
            version: None,
            sync_note: None,
        }
    }

    /// Full valid/invalid matrix shared verbatim with the JS `safeUrl` parity check.
    const URL_CASES: &[(&str, bool)] = &[
        ("https://github.com/a/b", true),
        ("HTTPS://example.org/a", true),
        ("HTTP://example.org", true),
        ("HTTPS://example.org", true),
        ("https://example.org", true),
        ("https://example.org/a(b)", true),
        ("https://example.org?q=1", true),
        ("https://example.org#f", true),
        ("https://user@example.org", true),
        ("https://user:pass@example.org", true),
        ("https://[::1]", true),
        ("https://[::1]:443/a", true),
        ("https://[2001:db8::1]/a", true),
        ("https://example.org:8080", true),
        ("https://example.org:", true),
        ("javascript:alert(1)", false),
        ("/relative", false),
        ("ftp://example.org/x", false),
        ("https://", false),
        ("https:///a", false),
        ("HTTPS://[ ]", false),
        ("https://[]", false),
        ("https://[::1", false),
        ("https://example.org/a b", false),
        ("https://example.org/\u{0}", false),
        ("https://example.org/\u{80}", false),
        ("https://example.org/\u{9f}", false),
        ("https://example.org/<script>", false),
        ("https://example.org/>", false),
        ("https://user@", false),
        ("https://:80", false),
        ("https://example.org:8o", false),
        ("https://example.org:65536", false),
        ("\thttps://x", false),
        ("", false),
        // P1-01 COS counterexamples: these all fail in `new URL` too.
        ("https://[abc]", false),
        ("https://example.org]", false),
        ("https://999.999.999.999", false),
        ("https://127.0.0.1/x", true),
        ("https://%00.example.org", false),
        ("https://%7f.example.org", false),
        ("https://example.org/a\u{FEFF}", false),
        ("https://exa[mple.org", false),
        ("https://[2001:db8::1", false),
        ("https://example.org/a[b]", true),
        ("https://example.org\u{85}", false),
        ("https://example.org\u{180e}", true),
        // R-06 / R-07 shared-authority counterexamples: bare `%` in the host,
        // multi-byte UTF-8 after `%`, and non-canonical all-digit hosts.
        ("https://%한.example.org", false),
        ("https://example.org%", false),
        ("https://example.org%20", false),
        ("https://999", false),
        ("https://999.999", false),
        ("https://999.999.999.999", false),
        ("https://010.0.0.1", false),
        ("https://1.2.3", false),
        ("https://1.2.3.4", true),
        ("https://0.0.0.0", true),
        ("https://255.255.255.255", true),
        ("https://256.0.0.1", false),
        ("https://example.org\\x", false),
        ("https://exa^mple.org", false),
        ("https://exa|mple.org", false),
        // R-07 COS R4 counterexamples: numeric last labels, raw backslashes in
        // the authority, and the valid DNS trailing-dot domain.
        ("https://example.123", false),
        ("https://999.999.", false),
        ("https://example.org\\@x:65536", false),
        ("https://a\\@b:80:90", false),
        ("https://010.0.0.1.", false),
        ("https://0x7f000001", false),
        ("https://example.org.", true),
        // R-07 final edge cases: empty labels / multiple dots after stripping
        // trailing dots, and Unicode dot lookalikes normalized to `.` first.
        ("https://example.123..", false),
        ("https://999.999..", false),
        ("https://010.0.0.1..", false),
        ("https://example.org..", false),
        ("https://a\u{3002}123", false),
        ("https://a\u{ff0e}123", false),
        ("https://a\u{ff61}123", false),
    ];

    #[test]
    fn url_validation_matrix_matches_expected() {
        for (url, want) in URL_CASES {
            assert_eq!(
                is_safe_http_url(url),
                *want,
                "is_safe_http_url({url:?}) should be {want}"
            );
        }
    }

    #[test]
    fn validation_rejects_unsafe_urls_and_cross_field_mismatch() {
        assert!(validate_atlas(&atlas_of(vec![sample_item("ok-model")])).is_ok());
        assert!(is_safe_http_url("https://github.com/a/b"));
        assert!(!is_safe_http_url("javascript:alert(1)"));
        assert!(!is_safe_http_url("/relative"));
        assert!(!is_safe_http_url("https://example.org/a b"));
        assert!(!is_safe_http_url("https://example.org/\u{0}"));

        for bad in [
            "javascript:alert(1)",
            "ftp://example.org/x",
            "https://example.org/a b",
        ] {
            let mut it = sample_item("bad-url");
            it.ref_url = Some(bad.to_string());
            let err = validate_atlas(&atlas_of(vec![it])).unwrap_err();
            assert!(
                err.to_string().contains("invalid ref URL"),
                "{bad} -> {err}"
            );
        }

        let mut it = sample_item("bad-variant-url");
        it.variants[0].url = "javascript:alert(1)".to_string();
        assert!(validate_atlas(&atlas_of(vec![it])).is_err());

        let mut it = sample_item("bad-gh-url");
        it.gh.as_mut().unwrap().url = "data:text/html,<script>".to_string();
        assert!(validate_atlas(&atlas_of(vec![it])).is_err());

        let mut it = sample_item("weights-mismatch");
        it.weights_bytes = Some(1_000_000_000);
        assert!(validate_atlas(&atlas_of(vec![it])).is_err());

        let mut it = sample_item("params-mismatch");
        it.params_ko = Some("10억".to_string());
        assert!(validate_atlas(&atlas_of(vec![it])).is_err());
    }

    #[test]
    fn semantic_checks_reject_zero_blank_and_divergent_values() {
        // Zero numeric values are meaningless even when the paired text is set.
        let mut zero_w = sample_item("zero-weights");
        zero_w.weights_bytes = Some(0);
        zero_w.weights = Some("0 KB".to_string());
        assert!(validate_atlas(&atlas_of(vec![zero_w])).is_err());

        let mut zero_p = sample_item("zero-params");
        zero_p.params = Some(0);
        zero_p.params_ko = Some("0".to_string());
        assert!(validate_atlas(&atlas_of(vec![zero_p])).is_err());

        // Blank display strings are rejected.
        let mut blank = sample_item("blank-weights");
        blank.weights_bytes = Some(1_000_000_000);
        blank.weights = Some("   ".to_string());
        assert!(validate_atlas(&atlas_of(vec![blank])).is_err());

        // Unparseable / wildly divergent text is rejected.
        let mut no_unit = sample_item("no-unit");
        no_unit.weights_bytes = Some(1_000_000_000);
        no_unit.weights = Some("1000".to_string());
        assert!(validate_atlas(&atlas_of(vec![no_unit])).is_err());

        let mut wild = sample_item("wild-weights");
        wild.weights_bytes = Some(1_000_000_000);
        wild.weights = Some("999 GB".to_string());
        assert!(validate_atlas(&atlas_of(vec![wild])).is_err());

        let mut wild_p = sample_item("wild-params");
        wild_p.params = Some(1_000_000_000);
        wild_p.params_ko = Some("999억".to_string());
        assert!(validate_atlas(&atlas_of(vec![wild_p])).is_err());

        // Agreeing values (within generous rounding) pass.
        let mut ok = sample_item("agreeing");
        ok.weights_bytes = Some(1_261_935_923);
        ok.weights = Some("1.3 GB".to_string());
        ok.tier = classify_tier(ok.weights_bytes);
        ok.params = Some(102_311_008);
        ok.params_ko = Some("1억".to_string());
        let ok_res = validate_atlas(&atlas_of(vec![ok]));
        assert!(ok_res.is_ok(), "{ok_res:?}");

        // Ranges parse when one endpoint carries the unit.
        let mut range = sample_item("range-params");
        range.params = Some(2_454_281_792);
        range.params_ko = Some("25억".to_string());
        assert!(validate_atlas(&atlas_of(vec![range])).is_ok());
        let mut range_w = sample_item("range-weights");
        range_w.weights_bytes = Some(5_000_000_000);
        range_w.weights = Some("4 ~ 6 GB".to_string());
        range_w.tier = classify_tier(range_w.weights_bytes);
        assert!(validate_atlas(&atlas_of(vec![range_w])).is_ok());
    }

    #[test]
    fn params_formatter_output_validates_and_approx_prefix_parses() {
        // Plain unitless integer from `format_params_ko(5000)` must round-trip.
        assert_eq!(format_params_ko(5000), "5,000");
        let mut small = sample_item("small-params");
        small.params = Some(5000);
        small.params_ko = Some("5,000".to_string());
        assert!(validate_atlas(&atlas_of(vec![small])).is_ok());

        // LEADING `~` / `약` are approximations, not range separators.
        let one = parse_magnitude("~1.2 GB", weight_unit, false).expect("~1.2 GB parses");
        assert_eq!(one.len(), 1);
        assert!((one[0].magnitude - 1.2e9).abs() < 1.0);
        assert!(one[0].is_approx);
        let kr = parse_magnitude("약 1.2 GB", weight_unit, false).expect("약 1.2 GB parses");
        assert_eq!(kr.len(), 1);
        assert!((kr[0].magnitude - 1.2e9).abs() < 1.0);
        assert!(kr[0].is_approx);

        // Genuine ranges still split and propagate the shared unit.
        let range = parse_magnitude("10 ~ 20 GB", weight_unit, false).expect("range parses");
        assert_eq!(range.len(), 2);
        assert!((range[0].magnitude - 10e9).abs() < 1.0);
        assert!((range[1].magnitude - 20e9).abs() < 1.0);

        let mut tilde = sample_item("tilde-weights");
        tilde.weights_bytes = Some(1_200_000_000);
        tilde.weights = Some("~1.2 GB".to_string());
        tilde.tier = classify_tier(tilde.weights_bytes);
        assert!(validate_atlas(&atlas_of(vec![tilde])).is_ok());
    }

    #[test]
    fn zero_magnitudes_and_wild_mismatches_are_rejected() {
        // Non-positive displayed magnitudes never pass, even if the numeric side
        // were non-zero.
        assert!(!magnitudes_agree(
            &parse_magnitude("0 GB", weight_unit, false).unwrap(),
            1_000_000_000
        ));
        assert!(!magnitudes_agree(
            &parse_magnitude("0억", param_unit, true).unwrap(),
            100_000_000
        ));

        // Weight mismatches must be rejected.
        let weight_cases: [(u64, &str); 4] = [
            (1_000_000_000, "0 GB"),
            (1_000_000_000, "2 GB"),
            (1_000_000, "1 GB"),
            (1_140_000_000, "1.00 GB"),
        ];
        for (i, (bytes, text)) in weight_cases.iter().enumerate() {
            let mut it = sample_item(&format!("wild-w-{i}"));
            it.weights_bytes = Some(*bytes);
            it.weights = Some((*text).to_string());
            it.tier = classify_tier(it.weights_bytes);
            assert!(
                validate_atlas(&atlas_of(vec![it])).is_err(),
                "weights {text:?} for {bytes:?} should fail"
            );
        }

        // Dedicated params / params_ko mismatches must be rejected.
        let param_cases: [(u64, &str); 3] = [
            (100_000_000, "0억"),
            (100_000_000, "100만"),
            (5_700, "5,000"),
        ];
        for (i, (params, text)) in param_cases.iter().enumerate() {
            let mut it = sample_item(&format!("wild-p-{i}"));
            it.params = Some(*params);
            it.params_ko = Some((*text).to_string());
            assert!(
                validate_atlas(&atlas_of(vec![it])).is_err(),
                "params_ko {text:?} for {params:?} should fail"
            );
        }

        // Legitimate formatter rounding still passes: 1.95 GB -> "2.0 GB".
        let mut rounded = sample_item("rounded");
        rounded.weights_bytes = Some(1_950_000_000);
        rounded.weights = Some("2.0 GB".to_string());
        rounded.tier = classify_tier(rounded.weights_bytes);
        assert!(validate_atlas(&atlas_of(vec![rounded])).is_ok());

        // `80억` accepts the rounded `8_030_277_632` (half-last-digit margin only).
        assert!(magnitudes_agree(
            &parse_magnitude("80억", param_unit, true).unwrap(),
            8_030_277_632
        ));

        // A unitless range `10 ~ 20` (parameter counts) parses at scale 1.0 and
        // agrees only with values inside the interval.
        let unitless_range =
            parse_magnitude("10 ~ 20", param_unit, true).expect("unitless range parses");
        assert_eq!(unitless_range.len(), 2);
        assert!(magnitudes_agree(&unitless_range, 15));
        assert!(!magnitudes_agree(&unitless_range, 25));
    }

    #[test]
    fn unitless_scope_is_separate_from_missing_unit() {
        // A lone unit on the second endpoint carries back to the first, so the
        // bare `10` endpoint is scaled (`10억 ~ 20억`), never left unitless.
        let r = parse_magnitude("10 ~ 20억", param_unit, true).expect("range parses");
        assert_eq!(r.len(), 2);
        assert!((r[0].magnitude - 1e9).abs() < 1.0);
        assert!((r[1].magnitude - 2e9).abs() < 1.0);
        assert!(magnitudes_agree(&r, 1_500_000_000));
        assert!(!magnitudes_agree(&r, 1_000_000));

        // `10 ~ 20만` must reject a 5,000 target.
        let man = parse_magnitude("10 ~ 20만", param_unit, true).expect("만 range parses");
        assert!(!magnitudes_agree(&man, 5_000));

        // A unitless integer parameter parses cleanly at scale 1.0, non-approx.
        let plain = parse_magnitude("5,000", param_unit, true).expect("5,000 parses");
        assert_eq!(plain.len(), 1);
        assert_eq!(plain[0].unit, 1.0);
        assert_eq!(plain[0].decimals, 0);
        assert!(!plain[0].is_approx);
        assert!((plain[0].magnitude - 5000.0).abs() < 1.0);
        assert!(magnitudes_agree(&plain, 5000));

        // Weights may NOT be unitless: a bare `1,000` has no parseable unit.
        assert!(parse_magnitude("1,000", weight_unit, false).is_none());
        assert!(parse_magnitude("500", weight_unit, false).is_none());
    }

    #[test]
    fn atomic_write_bytes_roundtrips_and_utf8_delegates() {
        let dir = std::env::temp_dir().join(format!("atlas-bytes-{}", unique_suffix()));
        let target = dir.join("blob.bin");
        atomic_write_bytes(&target, &[0u8, 1, 2, 255]).unwrap();
        assert_eq!(fs::read(&target).unwrap(), vec![0u8, 1, 2, 255]);
        atomic_write_bytes(&target, b"overwritten").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"overwritten");
        // No stray temp/backup siblings left behind.
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.contains(".tmp") || n.contains(".bak")
            })
            .collect();
        assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_total_network_failure_keeps_previous_measured_date() {
        let mut atlas = atlas_of(vec![sample_item("all-down")]);
        let api = FakeApi {
            gh: HashMap::new(),
            hf: HashMap::new(),
        };
        let report = sync_atlas(&mut atlas, &api, &FakeClock("2026-12-02"));
        assert_eq!(report.gh_ok, 0);
        assert_eq!(report.hf_ok, 0);
        assert!(!report.gh_err.is_empty() && !report.hf_err.is_empty());
        assert_eq!(atlas.measured, "2026-11-29");
        // The partial-failure note must be recorded so downstream renderers never
        // claim a full re-measurement.
        assert!(atlas
            .sync_note
            .as_deref()
            .is_some_and(|n| n.contains("부분 실패")));
    }

    #[test]
    fn sync_zero_targets_keeps_measured_and_records_zero_note() {
        // An item with no gh and no variants means zero network probes run at all.
        let mut it = sample_item("no-targets");
        it.gh = None;
        it.variants.clear();
        let mut atlas = atlas_of(vec![it]);
        let api = FakeApi {
            gh: HashMap::new(),
            hf: HashMap::new(),
        };
        let report = sync_atlas(&mut atlas, &api, &FakeClock("2026-12-02"));
        assert_eq!(report.gh_ok, 0);
        assert_eq!(report.hf_ok, 0);
        assert!(report.gh_err.is_empty() && report.hf_err.is_empty());
        assert_eq!(atlas.measured, "2026-11-29");
        // A 0-target run is not a full re-measurement, so it must not leave a
        // clean (absent) note that downstream renders as "전수 재실측".
        assert!(atlas
            .sync_note
            .as_deref()
            .is_some_and(|n| n.contains("0건 실측")));
    }

    #[test]
    fn sync_zero_targets_preserves_existing_note() {
        let mut it = sample_item("no-targets-prior-note");
        it.gh = None;
        it.variants.clear();
        let mut atlas = atlas_of(vec![it]);
        atlas.sync_note = Some("부분 실패: GH 오류 2건 · HF 오류 0건".to_string());
        let api = FakeApi {
            gh: HashMap::new(),
            hf: HashMap::new(),
        };
        sync_atlas(&mut atlas, &api, &FakeClock("2026-12-02"));
        // A 0-target no-op must preserve the prior note verbatim.
        assert_eq!(
            atlas.sync_note.as_deref(),
            Some("부분 실패: GH 오류 2건 · HF 오류 0건")
        );
        assert_eq!(atlas.measured, "2026-11-29");
    }

    #[test]
    fn sync_zero_targets_blank_note_falls_back_to_zero_note() {
        // A blank/whitespace prior note must be treated as absent and replaced
        // with the canonical 0-target note (never preserved as whitespace).
        for blank in ["", "   "] {
            let mut it = sample_item("no-targets-blank-note");
            it.gh = None;
            it.variants.clear();
            let mut atlas = atlas_of(vec![it]);
            atlas.sync_note = Some(blank.to_string());
            let api = FakeApi {
                gh: HashMap::new(),
                hf: HashMap::new(),
            };
            sync_atlas(&mut atlas, &api, &FakeClock("2026-12-02"));
            assert!(
                atlas
                    .sync_note
                    .as_deref()
                    .is_some_and(|n| n.contains("0건 실측")),
                "blank note {blank:?} should fall back, got {:?}",
                atlas.sync_note
            );
            assert_eq!(atlas.measured, "2026-11-29");
        }
    }

    #[test]
    fn sync_partial_failure_keeps_successful_date_and_records_note() {
        // One gh target succeeds, one fails: date advances, note is set.
        let mut atlas = atlas_of(vec![sample_item("partial")]);
        let mut gh_map = HashMap::new();
        gh_map.insert(
            "test/repo".to_string(),
            GhApiRepo {
                full_name: "test/repo".to_string(),
                html_url: "https://github.com/test/repo".to_string(),
                stargazers_count: 5,
                size: 1,
                license: None,
                pushed_at: None,
                created_at: None,
                archived: false,
            },
        );
        let api = FakeApi {
            gh: gh_map,
            hf: HashMap::new(),
        };
        let report = sync_atlas(&mut atlas, &api, &FakeClock("2026-12-02"));
        assert_eq!(report.gh_ok, 1);
        assert!(!report.hf_err.is_empty());
        assert_eq!(atlas.measured, "2026-12-02");
        assert!(atlas
            .sync_note
            .as_deref()
            .is_some_and(|n| n.contains("부분 실패")));
    }

    #[test]
    fn script_payload_escaping_blocks_comment_and_script_openers() {
        let escaped = escape_script_payload("a</script><!--x--><script>");
        assert!(escaped.contains("<\\/script>"));
        assert!(!escaped.contains("<!--"));
        assert!(!escaped.contains("<script"));
        assert!(escaped.contains("\\u003c!--"));
        assert!(escaped.contains("\\u003cscript"));
    }

    #[test]
    fn regression_non_of_shards_and_physics_ckpt_extensions_and_eok_rounding() {
        let indexed_shards = HfApiModel {
            id: Some("inclusionAI/LingSante-3.1-flash-MXFP4".to_string()),
            downloads: Some(1120),
            gated: serde_json::Value::Bool(false),
            safetensors: Some(HfSafetensors {
                total: Some(294_289_983_808),
            }),
            created_at: Some("2026-11-22T00:00:00Z".to_string()),
            siblings: vec![
                HfSibling {
                    rfilename: "model.safetensors.index.json".to_string(),
                    size: Some(50_000),
                    lfs: None,
                },
                HfSibling {
                    rfilename: "model-004-00017.safetensors".to_string(),
                    size: None,
                    lfs: Some(HfLfs {
                        size: Some(2_148_000_000),
                    }),
                },
                HfSibling {
                    rfilename: "model-004-00018.safetensors".to_string(),
                    size: None,
                    lfs: Some(HfLfs {
                        size: Some(2_148_000_000),
                    }),
                },
            ],
        };
        let m = measure_hf_model(&indexed_shards);
        assert_eq!(m.weights_bytes, Some(4_296_000_000));
        assert_eq!(m.n_ckpt, None);

        let phys = HfApiModel {
            id: Some("nvidia/healda-v2".to_string()),
            downloads: Some(146),
            gated: serde_json::Value::Bool(false),
            safetensors: None,
            created_at: None,
            siblings: vec![
                HfSibling {
                    rfilename: "healda_v2.checkpoint".to_string(),
                    size: None,
                    lfs: Some(HfLfs {
                        size: Some(3_670_000_000),
                    }),
                },
                HfSibling {
                    rfilename: "crps/model_best.mdlus".to_string(),
                    size: None,
                    lfs: Some(HfLfs {
                        size: Some(13_411_000_000),
                    }),
                },
                HfSibling {
                    rfilename: "ace2-era5.tar".to_string(),
                    size: None,
                    lfs: Some(HfLfs {
                        size: Some(5_470_000_000),
                    }),
                },
            ],
        };
        let pm = measure_hf_model(&phys);
        assert_eq!(pm.weights_bytes, Some(13_411_000_000));

        assert_eq!(format_params_ko(8_030_277_632), "80억");
        assert_eq!(format_params_ko(2_454_281_792), "25억");
        assert_eq!(format_params_ko(209_312_256), "2.1억");
    }
}
