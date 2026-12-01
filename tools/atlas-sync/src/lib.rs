pub mod ssr;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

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

/// Measure HF model weights & params deterministically from HF API response.
pub fn measure_hf_model(api: &HfApiModel) -> HfMeasurement {
    let params = api.safetensors.as_ref().and_then(|s| s.total);
    let gated = is_gated_value(&api.gated);
    let created_date = api
        .created_at
        .as_deref()
        .filter(|s| s.len() >= 10)
        .map(|s| s[..10].to_string());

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
        let mut v_seen = HashSet::new();
        for v in &it.variants {
            if !v_seen.insert(v.id.to_ascii_lowercase()) {
                errs.push(format!("{label}: duplicate variant '{}'", v.id));
            }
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

    // Prevent accidental `</script>` breakout inside JSON payload.
    let safe_json = json_str.replace("</", "<\\/");

    let mut out = String::with_capacity(html.len() + safe_json.len());
    out.push_str(&html[..content_start]);
    out.push_str(&safe_json);
    out.push_str(&html[content_end..]);
    Ok(out)
}

/// Atomically write UTF-8 file by writing sibling `.tmp` and renaming into place ([E16]⑤).
pub fn atomic_write_utf8(path: &Path, content: &str) -> Result<(), AtlasError> {
    let parent = path
        .parent()
        .ok_or_else(|| AtlasError::Io(format!("path has no parent: {}", path.display())))?;
    fs::create_dir_all(parent).map_err(|e| AtlasError::Io(e.to_string()))?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AtlasError::Io(format!("invalid file name: {}", path.display())))?;
    let tmp_path: PathBuf = parent.join(format!(".{file_name}.{}.tmp", std::process::id()));

    fs::write(&tmp_path, content.as_bytes()).map_err(|e| AtlasError::Io(e.to_string()))?;

    // On Windows, fs::rename fails if destination exists; handle safely with replace fallback.
    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        if path.exists() {
            let backup = parent.join(format!(".{file_name}.{}.bak", std::process::id()));
            let _ = fs::remove_file(&backup);
            fs::rename(path, &backup).map_err(|e| {
                let _ = fs::remove_file(&tmp_path);
                AtlasError::Io(format!("atomic swap backup failed ({rename_err}): {e}"))
            })?;
            if let Err(e2) = fs::rename(&tmp_path, path) {
                let _ = fs::rename(&backup, path);
                let _ = fs::remove_file(&tmp_path);
                return Err(AtlasError::Io(format!("atomic swap failed: {e2}")));
            }
            let _ = fs::remove_file(&backup);
        } else {
            let _ = fs::remove_file(&tmp_path);
            return Err(AtlasError::Io(format!("rename failed: {rename_err}")));
        }
    }
    Ok(())
}

pub struct SyncReport {
    pub total_items: usize,
    pub gh_ok: usize,
    pub gh_err: Vec<String>,
    pub hf_ok: usize,
    pub hf_err: Vec<String>,
}

/// Sync all items against GitHub & Hugging Face APIs using injected `ApiClient` & `Clock`.
pub fn sync_atlas(
    data: &mut RawAtlasData,
    client: &dyn ApiClient,
    clock: &dyn Clock,
) -> SyncReport {
    let mut gh_cache: HashMap<String, Result<GhApiRepo, String>> = HashMap::new();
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
                    .map_err(|e| e.to_string())
            });
            match res {
                Ok(api_repo) => {
                    apply_github_update(item, api_repo);
                    gh_ok += 1;
                }
                Err(msg) => {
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

    data.measured = clock.today_iso();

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
        };
        assert!(matches!(
            validate_atlas(&empty),
            Err(AtlasError::Validation(_))
        ));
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
