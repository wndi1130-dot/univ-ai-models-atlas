use crate::{
    escape_script_payload, is_safe_http_url, AtlasError, RawAtlasData, RawModelItem,
    VALID_CATEGORIES,
};
use std::collections::HashMap;

pub const SSR_JSONLD_START: &str = "<!-- SSR:JSONLD:START -->";
pub const SSR_JSONLD_END: &str = "<!-- SSR:JSONLD:END -->";
pub const SSR_NTOTAL_START: &str = "<!-- SSR:NTOTAL:START -->";
pub const SSR_NTOTAL_END: &str = "<!-- SSR:NTOTAL:END -->";
pub const SSR_FACTS_START: &str = "<!-- SSR:FACTS:START -->";
pub const SSR_FACTS_END: &str = "<!-- SSR:FACTS:END -->";
pub const SSR_CHGSUM_START: &str = "<!-- SSR:CHGSUM:START -->";
pub const SSR_CHGSUM_END: &str = "<!-- SSR:CHGSUM:END -->";
pub const SSR_COUNT_START: &str = "<!-- SSR:COUNT:START -->";
pub const SSR_COUNT_END: &str = "<!-- SSR:COUNT:END -->";
pub const SSR_ROWS_START: &str = "<!-- SSR:ROWS:START -->";
pub const SSR_ROWS_END: &str = "<!-- SSR:ROWS:END -->";
pub const SSR_COLOPHON_COUNT_START: &str = "<!-- SSR:COLOPHON_COUNT:START -->";
pub const SSR_COLOPHON_COUNT_END: &str = "<!-- SSR:COLOPHON_COUNT:END -->";
pub const SSR_EYEBROW_DATE_START: &str = "<!-- SSR:EYEBROW_DATE:START -->";
pub const SSR_EYEBROW_DATE_END: &str = "<!-- SSR:EYEBROW_DATE:END -->";
pub const SSR_COLOPHON_DATE_START: &str = "<!-- SSR:COLOPHON_DATE:START -->";
pub const SSR_COLOPHON_DATE_END: &str = "<!-- SSR:COLOPHON_DATE:END -->";

const TIERS: &[&str] = &[
    "노트북 CPU",
    "8GB GPU",
    "24GB GPU",
    "80GB GPU 1장",
    "GPU 여러 장",
];

fn esc_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn fam_of(category: &str) -> &'static str {
    match category {
        "생명과학(단백질·DNA·세포)" | "화학·신소재" => "sci",
        "월드 모델·영상 예측" | "AI 훈련 환경·시뮬레이터" | "로봇 AI" => {
            "world"
        }
        "범용 AI 도구·경량화" => "tool",
        _ => "pred",
    }
}

fn org_key(org_type: &str) -> &'static str {
    if org_type == "대학" {
        "uni"
    } else if org_type.starts_with("공공") {
        "inst"
    } else if org_type == "기업 연구소" {
        "corp"
    } else {
        "joint"
    }
}

/// First safe http(s) URL a crawler can follow from a static row, mirroring the
/// client-side detail view order: GitHub repo, reference page, then HF variant.
/// A repository that is gone is skipped so the name never leads to a 404.
fn primary_url(d: &RawModelItem) -> Option<&str> {
    d.gh.as_ref()
        .filter(|g| !g.gone)
        .map(|g| g.url.as_str())
        .filter(|u| is_safe_http_url(u))
        .or_else(|| d.ref_url.as_deref().filter(|u| is_safe_http_url(u)))
        .or_else(|| {
            d.variants
                .iter()
                .map(|v| v.url.as_str())
                .find(|u| is_safe_http_url(u))
        })
}

fn src_short(src: &str) -> &str {
    match src {
        "HF 메타데이터" | "HF 실측" => "HF 실측",
        "HF 저장소 전체" => "HF 저장소 전체",
        "HF 모델 카드" => "모델 카드",
        "공식 문서" => "공식 문서",
        "모델 이름 표기" => "이름 표기",
        other => other,
    }
}

fn fmt_commas(n: u64) -> String {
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

fn fmt_bytes_js(b: u64) -> String {
    if b == 0 {
        return String::new();
    }
    let bf = b as f64;
    if bf >= 1e11 {
        format!("{} GB", fmt_commas((bf / 1e9).round() as u64))
    } else if bf >= 1e9 {
        format!("{:.1} GB", bf / 1e9)
    } else if bf >= 1e6 {
        format!("{} MB", (bf / 1e6).round() as u64)
    } else {
        format!("{} KB", (bf / 1e3).round() as u64)
    }
}

fn fmt_stars_js(n: u64) -> String {
    if n >= 10_000 {
        let s = format!("{:.1}", n as f64 / 10_000.0);
        let trimmed = s.strip_suffix(".0").unwrap_or(&s);
        format!("{trimmed}만")
    } else {
        fmt_commas(n)
    }
}

fn render_badges(d: &RawModelItem) -> String {
    let mut out = Vec::new();
    if d.featured {
        out.push("<span class=\"b feat\">대표 추천</span>");
    }
    if d.added_in.as_deref() == Some("2026-11") {
        out.push(
            "<span class=\"b added\" title=\"2026년 11월 개정판에 새로 추가\">11월 추가</span>",
        );
    } else if d.updated_in.as_deref() == Some("2026-11") {
        out.push("<span class=\"b rev\" title=\"2026년 11월 개정판에서 새 세대·정보 갱신\">11월 갱신</span>");
    }
    if d.is_mit {
        out.push("<span class=\"b mit\">MIT</span>");
    }
    if d.is_new
        && d.added_in.as_deref() != Some("2026-11")
        && d.updated_in.as_deref() != Some("2026-11")
    {
        out.push("<span class=\"b\" title=\"2025년 하반기 이후 공개·개정\">신규</span>");
    }
    if d.gated {
        out.push(
            "<span class=\"b\" title=\"Hugging Face에서 이용 신청 후 내려받기\">신청제</span>",
        );
    }
    if d.gh.as_ref().map(|g| g.archived).unwrap_or(false) {
        out.push("<span class=\"b\" title=\"저장소가 보관 처리되어 더 이상 갱신되지 않음\">보관됨</span>");
    }
    if d.gh.as_ref().map(|g| g.gone).unwrap_or(false) {
        out.push("<span class=\"b\" title=\"GitHub 저장소가 열리지 않음(404). 별과 날짜는 마지막으로 잰 값\">저장소 닫힘</span>");
    }
    if out.is_empty() {
        String::new()
    } else {
        format!("<div class=\"badges\">{}</div>", out.join(""))
    }
}

fn render_params_cell(d: &RawModelItem) -> String {
    let Some(pko) = d.params_ko.as_deref() else {
        return "<span class=\"muted\">—</span>".to_string();
    };
    let title = d
        .params
        .map(|p| format!("{}개", fmt_commas(p)))
        .unwrap_or_default();
    let src = d.params_src.as_deref().map(src_short).unwrap_or("");
    format!(
        "<span class=\"v\" title=\"{}\">{}</span><span class=\"src\">{}</span>",
        esc_html(&title),
        esc_html(pko),
        esc_html(src)
    )
}

fn render_size_cell(d: &RawModelItem, fam: &str) -> String {
    if let Some(wb) = d.weights_bytes.filter(|&b| b > 0) {
        let pct = (((wb as f64).log10() - 6.0) / 6.0 * 100.0).clamp(3.0, 100.0);
        let w_label = d.weights.as_deref().unwrap_or("");
        let src = d.size_src.as_deref().map(src_short).unwrap_or("");
        return format!(
            "<span class=\"v\">{}</span><span class=\"bar\" aria-hidden=\"true\"><i style=\"width:{:.1}%;background:var(--{})\"></i></span><span class=\"src\">{}</span>",
            esc_html(w_label),
            pct,
            fam,
            esc_html(src)
        );
    }
    let repo_label =
        d.gh.as_ref()
            .and_then(|g| g.repo_kb)
            .filter(|&kb| kb > 0)
            .map(|kb| fmt_bytes_js(kb * 1000))
            .unwrap_or_default();
    if repo_label.is_empty() {
        "<span class=\"muted\">—</span>".to_string()
    } else {
        format!(
            "<span class=\"muted\">—</span><span class=\"src\">코드 {}</span>",
            esc_html(&repo_label)
        )
    }
}

fn render_tier_cell(d: &RawModelItem) -> String {
    let Some(tier) = d.tier.as_deref() else {
        return "<span class=\"muted\">—</span>".to_string();
    };
    let idx = TIERS.iter().position(|&t| t == tier).unwrap_or(0);
    format!("<span class=\"tier t{idx}\">{}</span>", esc_html(tier))
}

fn replace_marker_region(
    html: &str,
    start_marker: &str,
    end_marker: &str,
    replacement: &str,
) -> Result<String, AtlasError> {
    let start = html
        .find(start_marker)
        .ok_or(AtlasError::HtmlMarkerMissing)?;
    let content_start = start + start_marker.len();
    let rel_end = html[content_start..]
        .find(end_marker)
        .ok_or(AtlasError::HtmlMarkerMissing)?;
    let content_end = content_start + rel_end;
    let mut out = String::with_capacity(html.len() + replacement.len());
    out.push_str(&html[..content_start]);
    out.push_str(replacement);
    out.push_str(&html[content_end..]);
    Ok(out)
}

/// Generates a grounded JSON-LD @graph whose literal strings exist verbatim in visible HTML.
pub fn render_jsonld_graph(atlas: &RawAtlasData) -> Result<String, AtlasError> {
    let graph = serde_json::json!({
        "@context": "https://schema.org",
        "@graph": [
            {
                "@type": "Person",
                "@id": "https://wndi1130-dot.github.io/univ-ai-models-atlas/#author",
                "name": "wndi1130-dot",
                "url": "https://github.com/wndi1130-dot",
                "sameAs": [
                    "https://github.com/wndi1130-dot"
                ]
            },
            {
                "@type": "WebSite",
                "@id": "https://wndi1130-dot.github.io/univ-ai-models-atlas/#website",
                "name": "대학·연구소 AI 모델 도감",
                "url": "https://wndi1130-dot.github.io/univ-ai-models-atlas/",
                "inLanguage": "ko",
                "author": {
                    "@id": "https://wndi1130-dot.github.io/univ-ai-models-atlas/#author"
                }
            },
            {
                "@type": "Dataset",
                "@id": "https://wndi1130-dot.github.io/univ-ai-models-atlas/#dataset",
                "name": "대학·연구소 AI 모델 도감",
                "headline": "대학·연구소 AI 모델 도감",
                "description": format!("MIT·KAIST·스탠퍼드 등 대학과 공공·기업 연구소가 GitHub·Hugging Face에 공개한 오픈소스 AI 모델 {}종의 용도·파라미터 수·모델 파일 용량을 공개 API로 실측해 분야별로 정리한 데이터셋", atlas.items.len()),
                "url": "https://wndi1130-dot.github.io/univ-ai-models-atlas/",
                "version": atlas.measured,
                "dateModified": atlas.measured,
                "inLanguage": "ko",
                "isPartOf": {
                    "@id": "https://wndi1130-dot.github.io/univ-ai-models-atlas/#website"
                },
                "creator": {
                    "@id": "https://wndi1130-dot.github.io/univ-ai-models-atlas/#author"
                },
                "sameAs": [
                    "https://github.com/wndi1130-dot/univ-ai-models-atlas"
                ],
                "distribution": {
                    "@type": "DataDownload",
                    "encodingFormat": "application/json",
                    "contentUrl": "https://wndi1130-dot.github.io/univ-ai-models-atlas/data/models.json"
                }
            }
        ]
    });
    let serialized = serde_json::to_string(&graph).map_err(|e| AtlasError::Json(e.to_string()))?;
    let safe = escape_script_payload(&serialized);
    Ok(format!(
        "<script type=\"application/ld+json\">{safe}</script>"
    ))
}

/// Pre-renders all models, summary facts, and grounded JSON-LD directly into index.html
/// so non-JS AI crawlers see the exact same 210-model semantic table as human browsers.
pub fn render_ssr_into_html(html: &str, atlas: &RawAtlasData) -> Result<String, AtlasError> {
    let total = atlas.items.len();
    let added_n = atlas
        .items
        .iter()
        .filter(|d| d.added_in.as_deref() == Some("2026-11"))
        .count();
    let rev_n = atlas
        .items
        .iter()
        .filter(|d| d.updated_in.as_deref() == Some("2026-11"))
        .count();

    let (mut uni, mut inst, mut corp, mut joint) = (0usize, 0usize, 0usize, 0usize);
    let mut mit_n = 0usize;
    let mut weights_n = 0usize;
    for d in &atlas.items {
        match org_key(&d.org_type) {
            "uni" => uni += 1,
            "inst" => inst += 1,
            "corp" => corp += 1,
            _ => joint += 1,
        }
        if d.is_mit {
            mit_n += 1;
        }
        if d.weights_bytes.unwrap_or(0) > 0 {
            weights_n += 1;
        }
    }

    let facts_html = format!(
        "<dt>대학</dt><dd>{uni}종</dd><dt>공공·비영리 연구소</dt><dd>{inst}종</dd><dt>기업 연구소</dt><dd>{corp}종</dd><dt>공동 개발</dt><dd>{joint}종</dd><dt>MIT 개발·공동개발</dt><dd>{mit_n}종</dd><dt>11월판 신규·갱신</dt><dd>{}종</dd><dt>모델 파일 용량 확인</dt><dd>{weights_n}종</dd>",
        added_n + rev_n
    );
    let chg_summary = match atlas.sync_note.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(note) => format!(
            "신규 +{added_n}종 · 갱신 {rev_n}종 · 총 {total}종 ({})",
            esc_html(note)
        ),
        None => format!("신규 +{added_n}종 · 갱신 {rev_n}종 · 총 {total}종 전수 재실측"),
    };
    let count_str = format!("{total} / {total}종");

    // Sort indices in the exact default `cat` order used by assets/atlas.js
    let mut indexed: Vec<(usize, &RawModelItem)> = atlas.items.iter().enumerate().collect();
    indexed.sort_by(|(_, a), (_, b)| {
        let ca = VALID_CATEGORIES
            .iter()
            .position(|&c| c == a.category)
            .unwrap_or(0);
        let cb = VALID_CATEGORIES
            .iter()
            .position(|&c| c == b.category)
            .unwrap_or(0);
        let fa = u8::from(a.featured);
        let fb = u8::from(b.featured);
        let sa = a.gh.as_ref().and_then(|g| g.stars);
        let sb = b.gh.as_ref().and_then(|g| g.stars);
        ca.cmp(&cb)
            .then_with(|| fb.cmp(&fa))
            .then_with(|| match (sa, sb) {
                (Some(x), Some(y)) => y.cmp(&x),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            })
            .then_with(|| {
                // Compare in UTF-16 code units so SSR order matches JS's `<`
                // on strings (Rust's `str::cmp` is UTF-8 byte order, which
                // disagrees on BMP vs. supplementary-plane characters).
                let la = a.name.to_lowercase();
                let lb = b.name.to_lowercase();
                la.encode_utf16()
                    .cmp(lb.encode_utf16())
                    .then_with(|| a.name.encode_utf16().cmp(b.name.encode_utf16()))
            })
    });

    let mut cat_counts: HashMap<&str, usize> = HashMap::new();
    for (_, d) in &indexed {
        *cat_counts.entry(d.category.as_str()).or_insert(0) += 1;
    }

    let mut rows_html = String::with_capacity(total * 600);
    let mut last_cat: Option<&str> = None;
    for (orig_i, d) in &indexed {
        let fam = fam_of(&d.category);
        if last_cat != Some(d.category.as_str()) {
            last_cat = Some(d.category.as_str());
            let cnt = cat_counts.get(d.category.as_str()).copied().unwrap_or(0);
            rows_html.push_str(&format!(
                "<tr class=\"cat-break\"><td colspan=\"8\"><h3><i style=\"background:var(--{fam})\"></i>{}<small>{cnt}종</small></h3></td></tr>",
                esc_html(&d.category)
            ));
        }

        let name_html = match primary_url(d) {
            Some(u) => format!(
                "<a href=\"{}\" target=\"_blank\" rel=\"noopener\">{}</a>",
                esc_html(u),
                esc_html(&d.name)
            ),
            None => esc_html(&d.name),
        };
        let name_cell = format!(
            "<div class=\"name\">{name_html}</div><div class=\"org\">{}</div>{}",
            esc_html(&d.org),
            render_badges(d)
        );

        let stars_cell = match d.gh.as_ref().and_then(|g| g.stars) {
            Some(s) => esc_html(&fmt_stars_js(s)),
            None => "<span class=\"muted\">—</span>".to_string(),
        };
        let pushed_cell = match d.gh.as_ref().and_then(|g| g.pushed_at.as_deref()) {
            Some(p) => esc_html(&p.chars().take(10).collect::<String>()),
            None => "<span class=\"muted\">—</span>".to_string(),
        };

        rows_html.push_str(&format!(
            "<tr class=\"row\" id=\"m-{orig_i}\" data-i=\"{orig_i}\"><td class=\"c-name\">{name_cell}</td><td class=\"c-cat\"><span class=\"cat\"><i style=\"background:var(--{fam})\"></i>{}</span></td><td class=\"c-use\">{}</td><td class=\"num\" data-label=\"파라미터\">{}</td><td class=\"num\" data-label=\"모델 파일\">{}</td><td data-label=\"실행 규모\">{}</td><td class=\"num\" data-label=\"GitHub ★\">{stars_cell}</td><td class=\"num\" data-label=\"최근 커밋\">{pushed_cell}</td></tr>",
            esc_html(&d.category),
            esc_html(&d.use_desc),
            render_params_cell(d),
            render_size_cell(d, fam),
            render_tier_cell(d)
        ));
    }

    let jsonld_html = render_jsonld_graph(atlas)?;

    let mut out = html.to_string();
    out = replace_marker_region(&out, SSR_JSONLD_START, SSR_JSONLD_END, &jsonld_html)?;
    out = replace_marker_region(&out, SSR_NTOTAL_START, SSR_NTOTAL_END, &total.to_string())?;
    out = replace_marker_region(&out, SSR_FACTS_START, SSR_FACTS_END, &facts_html)?;
    out = replace_marker_region(&out, SSR_CHGSUM_START, SSR_CHGSUM_END, &chg_summary)?;
    out = replace_marker_region(&out, SSR_COUNT_START, SSR_COUNT_END, &count_str)?;
    out = replace_marker_region(&out, SSR_ROWS_START, SSR_ROWS_END, &rows_html)?;
    out = replace_marker_region(
        &out,
        SSR_COLOPHON_COUNT_START,
        SSR_COLOPHON_COUNT_END,
        &total.to_string(),
    )?;
    out = replace_marker_region(
        &out,
        SSR_EYEBROW_DATE_START,
        SSR_EYEBROW_DATE_END,
        &esc_html(&atlas.measured),
    )?;
    out = replace_marker_region(
        &out,
        SSR_COLOPHON_DATE_START,
        SSR_COLOPHON_DATE_END,
        &esc_html(&atlas.measured),
    )?;
    Ok(out)
}

/// Emits external JS data script so index.html contains zero inline data bloat while remaining file:// compatible.
pub fn render_models_js(atlas: &RawAtlasData) -> Result<String, AtlasError> {
    let compact = serde_json::to_string(atlas).map_err(|e| AtlasError::Json(e.to_string()))?;
    let safe = escape_script_payload(&compact);
    Ok(format!("window.__ATLAS_DATA__ = {safe};\n"))
}

/// Escapes Markdown link-text specials (backslash first so it cannot neutralise
/// the escapes we add) and flattens newlines into spaces.
fn md_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '[' => out.push_str("\\["),
            ']' => out.push_str("\\]"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '*' => out.push_str("\\*"),
            '_' => out.push_str("\\_"),
            '`' => out.push_str("\\`"),
            '<' => out.push_str("\\<"),
            '>' => out.push_str("\\>"),
            '#' => out.push_str("\\#"),
            '!' => out.push_str("\\!"),
            '|' => out.push_str("\\|"),
            '\n' | '\r' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out
}

/// Wraps an already-safe URL in angle brackets so parentheses/spaces can never
/// break the Markdown destination. Unsafe URLs fall back to the canonical site.
/// `is_safe_http_url` already rejects `<`, `>`, whitespace and control chars, so
/// the raw characters are preserved losslessly (no `%28`/`%29` mutation).
fn md_url(u: &str) -> String {
    if is_safe_http_url(u) && !u.contains('<') && !u.contains('>') {
        format!("<{u}>")
    } else {
        "<https://wndi1130-dot.github.io/univ-ai-models-atlas/>".to_string()
    }
}

/// Deterministically compiles an llms.txt v2.1 agent index from data/models.json (single source of truth).
pub fn render_llms_txt(atlas: &RawAtlasData) -> String {
    let base = "https://wndi1130-dot.github.io/univ-ai-models-atlas";
    let mut md = String::new();
    md.push_str("# 대학·연구소 AI 모델 도감 (Open-Source University & Lab AI Models Atlas)\n");
    let sync_note = atlas.sync_note.as_deref().filter(|s| !s.trim().is_empty());
    md.push_str(&format!(
        "> MIT·KAIST·스탠퍼드 등 세계 대학·공공연구소·기업 연구소가 GitHub·Hugging Face에 공개한 오픈소스 AI 모델 {}종의 용도, 파라미터 수, 모델 파일 용량, 실행 규모, GitHub 별 수와 최근 커밋을 공개 API로 실측한 도감 (실측 기준일: {}).\n",
        atlas.items.len(),
        atlas.measured
    ));
    match sync_note {
        Some(note) => md.push_str(&format!(
            ">\n> 주의 — 이번 갱신은 완전한 전수 재실측이 아닙니다: {} (일부 항목은 직전 실측값을 유지).\n\n",
            md_text(note)
        )),
        None => md.push('\n'),
    }
    md.push_str("## Canonical Sources\n");
    md.push_str(&format!(
        "- [대학·연구소 AI 모델 도감 웹 페이지]({base}/): 전체 {}종 사전 렌더링 HTML 테이블 및 인터랙티브 필터\n",
        atlas.items.len()
    ));
    md.push_str(&format!(
        "- [원본 실측 JSON 데이터셋]({base}/data/models.json): 전 항목 파라미터·가중치 바이트·GitHub/Hugging Face 메타데이터\n"
    ));
    md.push_str("- [GitHub 저장소](https://github.com/wndi1130-dot/univ-ai-models-atlas): Rust 실측 CLI(`tools/atlas-sync`) 및 개정 내역\n\n");

    md.push_str("## Categories & Featured Models\n");
    for &cat in VALID_CATEGORIES {
        let cat_items: Vec<&RawModelItem> =
            atlas.items.iter().filter(|d| d.category == cat).collect();
        if cat_items.is_empty() {
            continue;
        }
        md.push_str(&format!("\n### {cat} ({}종)\n", cat_items.len()));
        for d in cat_items.iter().filter(|d| d.featured).take(5) {
            let repo_link =
                d.gh.as_ref()
                    .map(|g| g.url.as_str())
                    .unwrap_or("https://wndi1130-dot.github.io/univ-ai-models-atlas/");
            let size = d.weights.as_deref().unwrap_or("가중치 미공개/코드");
            let params = d.params_ko.as_deref().unwrap_or("—");
            md.push_str(&format!(
                "- [{}]({}): {} — 파라미터 {}, 용량 {}, {}\n",
                md_text(&d.name),
                md_url(repo_link),
                md_text(&d.org),
                md_text(params),
                md_text(size),
                md_text(&d.use_desc)
            ));
        }
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GhInfo;

    #[test]
    fn ssr_renders_rows_jsonld_and_llms_deterministically() {
        let atlas = RawAtlasData {
            measured: "2026-11-29".to_string(),
            prev_measured: Some("2026-09-11".to_string()),
            version: Some("2026-11".to_string()),
            sync_note: None,
            items: vec![RawModelItem {
                name: "KORMo-10B".to_string(),
                category: "범용 AI 도구·경량화".to_string(),
                org: "KAIST".to_string(),
                org_type: "대학".to_string(),
                use_desc: "한국어 오픈 연구 모델".to_string(),
                is_mit: false,
                featured: true,
                is_new: true,
                added_in: Some("2026-11".to_string()),
                updated_in: None,
                released: None,
                note: None,
                ref_url: None,
                gh: Some(GhInfo {
                    full_name: "kaist/kormo".to_string(),
                    url: "https://github.com/kaist/kormo".to_string(),
                    stars: Some(1234),
                    repo_kb: Some(500),
                    license: Some("Apache-2.0".to_string()),
                    pushed_at: Some("2026-11-28T00:00:00Z".to_string()),
                    created_at: Some("2026-10-01T00:00:00Z".to_string()),
                    archived: false,
                    gone: false,
                }),
                params: Some(10_000_000_000),
                params_ko: Some("100억".to_string()),
                params_src: Some("HF 메타데이터".to_string()),
                weights_bytes: Some(20_000_000_000),
                weights: Some("20.0 GB".to_string()),
                size_src: Some("HF 실측".to_string()),
                size_ref: None,
                repo_weights_total: None,
                n_ckpt: None,
                pipeline: false,
                variants: Vec::new(),
                variant_range: None,
                hf_downloads: None,
                gated: false,
                tier: Some("24GB GPU".to_string()),
            }],
        };

        let rendered = render_ssr_into_html(&full_tpl(), &atlas).expect("ssr ok");
        assert!(rendered.contains("KORMo-10B"));
        assert!(rendered.contains("KAIST"));
        assert!(rendered.contains("application/ld+json"));
        // Both date markers must be synchronized to `atlas.measured`.
        assert!(rendered.contains(&format!(
            "{SSR_EYEBROW_DATE_START}2026-11-29{SSR_EYEBROW_DATE_END}"
        )));
        assert!(rendered.contains(&format!(
            "{SSR_COLOPHON_DATE_START}2026-11-29{SSR_COLOPHON_DATE_END}"
        )));
        assert!(!rendered.contains("2026-09-11"), "{rendered}");
        let llms = render_llms_txt(&atlas);
        assert!(llms.contains("KORMo-10B"));
        assert!(llms.contains("2026-11-29"));
    }

    fn item(name: &str, org: &str) -> RawModelItem {
        RawModelItem {
            name: name.to_string(),
            category: "범용 AI 도구·경량화".to_string(),
            org: org.to_string(),
            org_type: "대학".to_string(),
            use_desc: "설명 [대괄호] (괄호)\n둘째 줄".to_string(),
            is_mit: false,
            featured: true,
            is_new: false,
            added_in: None,
            updated_in: None,
            released: None,
            note: None,
            ref_url: None,
            gh: Some(GhInfo {
                full_name: "x/y".to_string(),
                url: "https://github.com/x/y".to_string(),
                stars: Some(0),
                repo_kb: None,
                license: None,
                pushed_at: Some("2026-11-28T00:00:00Z".to_string()),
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
            variants: Vec::new(),
            variant_range: None,
            hf_downloads: None,
            gated: false,
            tier: None,
        }
    }

    /// Template containing every marker `render_ssr_into_html` must replace.
    fn full_tpl() -> String {
        format!(
            "{SSR_JSONLD_START}{SSR_JSONLD_END}{SSR_NTOTAL_START}{SSR_NTOTAL_END}{SSR_FACTS_START}{SSR_FACTS_END}{SSR_CHGSUM_START}{SSR_CHGSUM_END}{SSR_COUNT_START}{SSR_COUNT_END}{SSR_ROWS_START}{SSR_ROWS_END}{SSR_COLOPHON_COUNT_START}{SSR_COLOPHON_COUNT_END}{SSR_EYEBROW_DATE_START}2026-09-11{SSR_EYEBROW_DATE_END}{SSR_COLOPHON_DATE_START}2026-09-11{SSR_COLOPHON_DATE_END}"
        )
    }

    #[test]
    fn ssr_pushed_at_multibyte_prefix_does_not_panic() {
        let mut it = item("멀티바이트모델", "서울대");
        it.gh.as_mut().unwrap().pushed_at = Some("2026년 11월 29일 갱신".to_string());
        let tpl = full_tpl();
        let rendered = render_ssr_into_html(&tpl, &atlas_of(vec![it])).expect("ssr ok");
        assert!(rendered.contains("멀티바이트모델"));
        assert!(rendered.contains("2026년 11월"));
    }

    #[test]
    fn llms_escapes_markdown_specials_and_newlines() {
        let atlas = atlas_of(vec![item("모델 [A] (B)", "대학 (C)")]);
        let llms = render_llms_txt(&atlas);
        assert!(llms.contains("모델 \\[A\\] \\(B\\)"), "{llms}");
        assert!(llms.contains("대학 \\(C\\)"));
        assert!(llms.contains("\\[대괄호\\] \\(괄호\\) 둘째 줄"));
        assert!(!llms.contains("(B)](https://github.com/x/y)"));
    }

    #[test]
    fn ssr_name_cell_links_only_to_safe_absolute_urls() {
        let tpl = full_tpl();
        let linked = render_ssr_into_html(&tpl, &atlas_of(vec![item("링크모델", "서울대")]))
            .expect("ssr ok");
        assert!(
            linked.contains(
                "<div class=\"name\"><a href=\"https://github.com/x/y\" target=\"_blank\" rel=\"noopener\">링크모델</a></div>"
            ),
            "{linked}"
        );

        let mut unsafe_it = item("위험모델", "서울대");
        unsafe_it.gh = None;
        unsafe_it.ref_url = Some("javascript:alert(1)".to_string());
        let bare = render_ssr_into_html(&tpl, &atlas_of(vec![unsafe_it])).expect("ssr ok");
        assert!(
            bare.contains("<div class=\"name\">위험모델</div>"),
            "{bare}"
        );
    }

    #[test]
    fn ssr_name_cell_skips_a_repo_that_is_gone() {
        let tpl = full_tpl();
        let mut it = item("닫힌모델", "서울대");
        it.gh.as_mut().unwrap().gone = true;
        it.variants = vec![crate::Variant {
            id: "x/y".to_string(),
            url: "https://huggingface.co/x/y".to_string(),
            params_ko: None,
            size: None,
            bytes: None,
            gated: false,
        }];
        let html = render_ssr_into_html(&tpl, &atlas_of(vec![it.clone()])).expect("ssr ok");
        assert!(
            html.contains("<a href=\"https://huggingface.co/x/y\""),
            "{html}"
        );
        assert!(!html.contains("href=\"https://github.com/x/y\""));
        assert!(html.contains("저장소 닫힘"));

        // With nothing else to link to, the name is plain text.
        it.variants.clear();
        let bare = render_ssr_into_html(&tpl, &atlas_of(vec![it])).expect("ssr ok");
        assert!(
            bare.contains("<div class=\"name\">닫힌모델</div>"),
            "{bare}"
        );
    }

    #[test]
    fn ssr_default_name_order_is_ascii_lowercase_first() {
        let atlas = atlas_of(vec![item("beta-model", "A"), item("Alpha-model", "B")]);
        let tpl = full_tpl();
        let rendered = render_ssr_into_html(&tpl, &atlas).expect("ssr ok");
        let alpha = rendered.find("Alpha-model").unwrap();
        let beta = rendered.find("beta-model").unwrap();
        assert!(alpha < beta, "lowercase-insensitive order expected");
    }

    #[test]
    fn ssr_sort_uses_utf16_code_units_like_js() {
        // JS compares UTF-16 code units: 0xD83D (surrogate of U+1F600) < 0xE000,
        // so the emoji name sorts first. UTF-8 byte order would invert this.
        let atlas = atlas_of(vec![
            item("\u{E000}Model", "A"),
            item("\u{1F600}Model", "B"),
        ]);
        let rendered = render_ssr_into_html(&full_tpl(), &atlas).expect("ssr ok");
        let emoji = rendered.find("\u{1F600}Model").unwrap();
        let bmp = rendered.find("\u{E000}Model").unwrap();
        assert!(emoji < bmp, "UTF-16 order must match JS: emoji first");

        // Document why Rust's native `str::cmp` (UTF-8 / scalar order) disagrees:
        // in UTF-16 the emoji's leading surrogate 0xD83D precedes 0xE000.
        assert_eq!(
            "\u{1F600}".encode_utf16().next(),
            Some(0xD83D),
            "surrogate must precede U+E000 in UTF-16"
        );
        // The leading surrogate is 0xD83D, numerically below U+E000 (0xE000),
        // which is why UTF-16 ordering — and therefore JS `<` — puts it first.
        let emoji_units = "\u{1F600}Model".encode_utf16().collect::<Vec<_>>();
        let bmp_units = "\u{E000}Model".encode_utf16().collect::<Vec<_>>();
        assert!(emoji_units < bmp_units);
    }

    #[test]
    fn ssr_partial_sync_note_replaces_full_remediation_claim() {
        let mut atlas = atlas_of(vec![item("부분모델", "서울대")]);
        atlas.sync_note = Some("부분 실패: GH 오류 3건 · HF 오류 5건".to_string());
        let rendered = render_ssr_into_html(&full_tpl(), &atlas).expect("ssr ok");
        assert!(!rendered.contains("전수 재실측"), "{rendered}");
        assert!(rendered.contains("부분 실패: GH 오류 3건 · HF 오류 5건"));
        assert!(rendered.contains("총 1종 ("));

        let llms = render_llms_txt(&atlas);
        assert!(
            llms.contains("완전한 전수 재실측이 아닙니다"),
            "partial-sync note missing from llms header: {llms}"
        );
        assert!(llms.contains("GH 오류 3건"));

        // Blank notes are treated as absent.
        atlas.sync_note = Some("   ".to_string());
        let clean = render_ssr_into_html(&full_tpl(), &atlas).expect("ssr ok");
        assert!(clean.contains("전수 재실측"));
    }

    #[test]
    fn md_text_escapes_backslash_first_and_all_specials() {
        assert_eq!(md_text("A\\]B"), "A\\\\\\]B");
        assert_eq!(md_text("*_`<>#!|"), "\\*\\_\\`\\<\\>\\#\\!\\|".to_string());
        // Backslash escaping means a literal `\]` cannot unescape the bracket.
        assert_eq!(md_text("]"), "\\]");
    }

    #[test]
    fn md_url_preserves_parentheses_in_angle_brackets() {
        assert_eq!(
            md_url("https://example.org/a(b)"),
            "<https://example.org/a(b)>"
        );
        assert!(!md_url("https://example.org/a(b)").contains("%28"));
        assert_eq!(
            md_url("https://example.org/a b"),
            "<https://wndi1130-dot.github.io/univ-ai-models-atlas/>"
        );
        assert_eq!(
            md_url("javascript:alert(1)"),
            "<https://wndi1130-dot.github.io/univ-ai-models-atlas/>"
        );

        let mut it = item("괄호모델", "서울대");
        it.gh.as_mut().unwrap().url = "https://example.org/a(b)".to_string();
        let llms = render_llms_txt(&atlas_of(vec![it]));
        assert!(
            llms.contains("](<https://example.org/a(b)>):"),
            "lossless angle-bracket destination expected: {llms}"
        );
    }

    fn atlas_of(items: Vec<RawModelItem>) -> RawAtlasData {
        RawAtlasData {
            measured: "2026-11-29".to_string(),
            prev_measured: None,
            version: None,
            sync_note: None,
            items,
        }
    }
}
