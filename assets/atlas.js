(function () {
  "use strict";
  var DATA = window.__ATLAS_DATA__ || JSON.parse(document.getElementById("atlas-data").textContent);
  var CATS = ["시계열·표 데이터 예측", "금융·경제 예측", "날씨·기후·환경", "건강·의료 예측", "인간 행동·사회 시뮬레이션",
    "생명과학(단백질·DNA·세포)", "화학·신소재", "월드 모델·영상 예측", "AI 훈련 환경·시뮬레이터", "로봇 AI", "범용 AI 도구·경량화"];
  var FAMS = [["pred", "예측"], ["sci", "과학"], ["world", "세계·로봇"], ["tool", "도구"]];
  var FAM_OF = { "생명과학(단백질·DNA·세포)": "sci", "화학·신소재": "sci", "월드 모델·영상 예측": "world",
    "AI 훈련 환경·시뮬레이터": "world", "로봇 AI": "world", "범용 AI 도구·경량화": "tool" };
  var ORGS = [["uni", "대학"], ["inst", "공공·비영리 연구소"], ["corp", "기업 연구소"], ["joint", "공동 개발"]];
  var TIERS = ["노트북 CPU", "8GB GPU", "24GB GPU", "80GB GPU 1장", "GPU 여러 장"];
  var TIER_EDGES = [1e6, 1e9, 6e9, 20e9, 70e9, 1e12];

  function orgKey(t) {
    if (!t) return "joint";
    if (t === "대학") return "uni";
    if (t.indexOf("공공") === 0) return "inst";
    if (t === "기업 연구소") return "corp";
    return "joint";
  }
  // Characters forbidden in a URL, matched exactly in Rust's url_has_forbidden_char:
  // ECMAScript \s, C0 controls, DEL/C1 controls, BOM (U+FEFF), and angle brackets.
  var URL_BAD_CHAR = /[\s\u0000-\u001f\u007f-\u009f\ufeff<>]/;
  // True when the LAST dot label looks numeric: a non-empty ASCII-digit run
  // ("999", "123") or a `0x`-prefixed ASCII hex run ("0x7f000001", "0x").
  function looksNumericLastLabel(label) {
    if (!label) return false;
    if (/^[0-9]+$/.test(label)) return true;
    return label.length >= 2 && label.slice(0, 2).toLowerCase() === "0x" && /^[0-9a-fA-F]*$/.test(label.slice(2));
  }
  // Strict canonical four-octet IPv4: 4 labels, each "0" or [1-9][0-9]{0,2} <= 255, no trailing dot.
  function isStrictIpv4(h) {
    if (h.charAt(h.length - 1) === ".") return false;
    var p = h.split(".");
    if (p.length !== 4) return false;
    for (var i = 0; i < 4; i++) {
      if (!/^(?:0|[1-9][0-9]{0,2})$/.test(p[i])) return false;
      if (parseInt(p[i], 10) > 255) return false;
    }
    return true;
  }
  // Shared URL-authority contract, mirrored exactly by Rust's `safe_authority`:
  // 1. only http(s)://; the URL_BAD_CHAR filter rejects \s/C0/DEL-C1/BOM/<>, and
  //    a bare `%` (or any bad char) is additionally invalid in the host below;
  // 2. a non-empty authority before /?#, optional userinfo@ stripped at the
  //    LAST `@`, and a non-empty host+port;
  // 3. [IPv6] must be accepted by WHATWG `new URL`, optional :port;
  // 4. a raw `\` anywhere in the authority is rejected; an unbracketed host
  //    rejects `%`, `\`, `^`, `|`, a second colon and raw brackets; Unicode
  //    dot lookalikes (U+3002, U+FF0E, U+FF61) are normalized to `.` before
  //    label inspection, and empty labels (leading dot or `..`) are invalid;
  //    when the LAST dot label (after stripping ALL trailing dots) looks
  //    numeric (digits or `0x`-hex) it must be strict IPv4, so `999`,
  //    `999.999.`, `999.999..`, `010.0.0.1.`, `0x7f000001`, and
  //    `example.123` are all invalid while `example.org.` stays valid;
  // 5. a port is "" or decimal digits 0..=65535.
  function safeUrl(u) {
    var s = String(u == null ? "" : u);
    if (!/^https?:\/\//i.test(s)) return "";
    if (URL_BAD_CHAR.test(s)) return "";
    // Require a non-empty raw authority so `https:///a` is rejected like Rust
    // (WHATWG would otherwise parse it as host "a").
    var auth = /^https?:\/\/([^/?#]*)/i.exec(s);
    if (!auth || !auth[1]) return "";
    if (auth[1].indexOf("\\") >= 0) return "";
    // Strip userinfo at the LAST `@`; the host+port must be non-empty.
    var at = auth[1].lastIndexOf("@");
    var hostPort = at >= 0 ? auth[1].slice(at + 1) : auth[1];
    if (!hostPort) return "";
    if (hostPort.charAt(0) !== "[") {
      var host = hostPort.split(":")[0];
      if (!host || host.indexOf(":") >= 0) return "";
      if (/[[\]]/.test(host)) return "";
      if (host.indexOf("%") >= 0) return "";
      if (/[\\^|]/.test(host)) return "";
      // Normalize Unicode dot lookalikes (U+3002, U+FF0E, U+FF61) to ASCII `.`
      // before inspecting labels, then reject empty labels (leading dot or `..`).
      var normHost = host.replace(/[\u3002\uff0e\uff61]/g, ".");
      if (normHost.charAt(0) === "." || normHost.indexOf("..") >= 0) return "";
      var stripped = normHost.replace(/\.+$/, "");
      if (!stripped) return "";
      var lastLabel = stripped.slice(stripped.lastIndexOf(".") + 1);
      if (looksNumericLastLabel(lastLabel) && !isStrictIpv4(host)) return "";
    }
    var parsed;
    try { parsed = new URL(s); } catch (e) { return ""; }
    if ((parsed.protocol === "http:" || parsed.protocol === "https:") && parsed.hostname) return s;
    return "";
  }
  function linkAttrs(u) {
    var safe = safeUrl(u);
    return safe ? ' href="' + esc(safe) + '" target="_blank" rel="noopener"' : "";
  }
  function esc(s) {
    return String(s == null ? "" : s).replace(/[&<>"']/g, function (c) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c];
    });
  }
  function fmtBytes(b) {
    if (!b) return "";
    if (b >= 1e11) return Math.round(b / 1e9).toLocaleString("ko-KR") + " GB";
    if (b >= 1e9) return (b / 1e9).toFixed(1) + " GB";
    if (b >= 1e6) return Math.round(b / 1e6) + " MB";
    return Math.round(b / 1e3) + " KB";
  }
  function fmtStars(n) {
    if (n == null) return "";
    if (n >= 10000) return (n / 10000).toFixed(1).replace(/\.0$/, "") + "만";
    return n.toLocaleString("ko-KR");
  }
  var SRC_SHORT = { "HF 메타데이터": "HF 실측", "HF 실측": "HF 실측", "HF 저장소 전체": "HF 저장소 전체",
    "HF 모델 카드": "모델 카드", "공식 문서": "공식 문서", "모델 이름 표기": "이름 표기" };

  /* ---------- theme toggle ---------- */
  var themeBtn = document.getElementById("btn-theme");
  function currentTheme() {
    var attr = document.documentElement.getAttribute("data-theme");
    if (attr === "light" || attr === "dark") return attr;
    return window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
  }
  function applyTheme(t, persist) {
    document.documentElement.setAttribute("data-theme", t);
    themeBtn.textContent = t === "dark" ? "라이트 모드" : "다크 모드";
    if (persist) { try { localStorage.setItem("atlas-theme", t); } catch (e) {} }
  }
  (function () {
    var saved = null;
    try { saved = localStorage.getItem("atlas-theme"); } catch (e) {}
    if (saved === "light" || saved === "dark") applyTheme(saved, false);
    else themeBtn.textContent = currentTheme() === "dark" ? "라이트 모드" : "다크 모드";
  })();
  themeBtn.addEventListener("click", function () {
    applyTheme(currentTheme() === "dark" ? "light" : "dark", true);
  });

  var items = DATA.items.map(function (d, i) {
    var gh = d.gh || {};
    return Object.assign({}, d, {
      i: i, fam: FAM_OF[d.category] || "pred", orgk: orgKey(d.org_type),
      catIdx: Math.max(0, CATS.indexOf(d.category)),
      stars: gh.stars == null ? null : gh.stars, pushed: gh.pushed_at || null,
      isUpd: !!(d.added_in || d.updated_in),
      hay: [d.name, d.org, d.use, d.category, d.note || "", gh.full_name || ""].concat((d.variants || []).map(function (v) { return v.id; }))
        .join(" ").toLowerCase()
    });
  });

  var DEFAULTS = { q: "", fam: "all", cat: "all", org: "all", upd: false, mit: false, feat: false, w: false, nw: false };
  var state = Object.assign({ sort: "cat" }, DEFAULTS);
  var open = {};

  /* ---------- read URL query state ---------- */
  (function () {
    try {
      var sp = new URLSearchParams(window.location.search);
      if (sp.get("q")) state.q = sp.get("q");
      if (sp.get("fam") && ["all", "pred", "sci", "world", "tool"].indexOf(sp.get("fam")) >= 0) state.fam = sp.get("fam");
      if (sp.get("cat") && CATS.indexOf(sp.get("cat")) >= 0) { state.cat = sp.get("cat"); state.fam = FAM_OF[state.cat] || "pred"; }
      if (sp.get("org") && ["all", "uni", "inst", "corp", "joint"].indexOf(sp.get("org")) >= 0) state.org = sp.get("org");
      if (sp.get("upd") === "1") state.upd = true;
      if (sp.get("mit") === "1") state.mit = true;
      if (sp.get("feat") === "1") state.feat = true;
      if (sp.get("w") === "1") state.w = true;
      if (sp.get("nw") === "1") state.nw = true;
      if (sp.get("sort") && ["cat", "size_desc", "size_asc", "params_desc", "stars_desc", "pushed_desc", "name_asc"].indexOf(sp.get("sort")) >= 0) {
        state.sort = sp.get("sort");
      }
    } catch (e) {}
  })();

  function writeUrlState() {
    try {
      if (window.location.protocol === "file:") return;
      var sp = new URLSearchParams();
      if (state.q.trim()) sp.set("q", state.q);
      if (state.fam !== "all") sp.set("fam", state.fam);
      if (state.cat !== "all") sp.set("cat", state.cat);
      if (state.org !== "all") sp.set("org", state.org);
      if (state.upd) sp.set("upd", "1");
      if (state.mit) sp.set("mit", "1");
      if (state.feat) sp.set("feat", "1");
      if (state.w) sp.set("w", "1");
      if (state.nw) sp.set("nw", "1");
      if (state.sort !== "cat") sp.set("sort", state.sort);
      var qs = sp.toString();
      var next = window.location.pathname + (qs ? "?" + qs : "") + window.location.hash;
      window.history.replaceState(null, "", next);
    } catch (e) {}
  }

  /* ---------- header facts & metadata ---------- */
  document.getElementById("eyebrow").textContent = "GitHub API · Hugging Face API 실측 · " + (DATA.measured || "2026-11-29");
  document.getElementById("n-total").textContent = items.length;
  document.getElementById("colophon-date").textContent = DATA.measured || "2026-11-29";
  document.getElementById("colophon-count").textContent = items.length;
  (function () {
    var addedN = items.filter(function (d) { return d.added_in === "2026-11"; }).length;
    var revN = items.filter(function (d) { return d.updated_in === "2026-11"; }).length;
    var tail = (typeof DATA.sync_note === "string" && DATA.sync_note.trim()) ? " (" + DATA.sync_note + ")" : " 전수 재실측";
    document.getElementById("chg-summary").textContent = "신규 +" + addedN + "종 · 갱신 " + revN + "종 · 총 " + items.length + "종" + tail;
    var c = { uni: 0, inst: 0, corp: 0, joint: 0 };
    items.forEach(function (d) { c[d.orgk]++; });
    var rows = [["대학", c.uni], ["공공·비영리 연구소", c.inst], ["기업 연구소", c.corp], ["공동 개발", c.joint],
      ["MIT 개발·공동개발", items.filter(function (d) { return d.is_mit; }).length],
      ["11월판 신규·갱신", addedN + revN],
      ["모델 파일 용량 확인", items.filter(function (d) { return d.weights_bytes; }).length]];
    document.getElementById("facts").innerHTML = rows.map(function (r) {
      return "<dt>" + esc(r[0]) + "</dt><dd>" + r[1] + "종</dd>";
    }).join("");
  })();

  /* ---------- share button ---------- */
  var shareBtn = document.getElementById("btn-share");
  shareBtn.addEventListener("click", function () {
    writeUrlState();
    var url = window.location.href;
    function markCopied() {
      shareBtn.dataset.copied = "true";
      shareBtn.textContent = "복사됨 ✓";
      setTimeout(function () { delete shareBtn.dataset.copied; shareBtn.textContent = "링크 복사"; }, 1800);
    }
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(url).then(markCopied).catch(function () { window.prompt("공유 주소", url); });
    } else {
      window.prompt("공유 주소", url);
    }
  });

  /* ---------- filters ---------- */
  var famBox = document.getElementById("fam-chips");
  famBox.innerHTML = [["all", "전체"]].concat(FAMS).map(function (f) {
    var dot = f[0] === "all" ? "" : '<i style="background:var(--' + f[0] + ')"></i>';
    return '<button type="button" class="chip" data-fam="' + f[0] + '">' + dot + esc(f[1]) + "</button>";
  }).join("");
  var orgBox = document.getElementById("org-chips");
  orgBox.innerHTML = [["all", "모든 기관"]].concat(ORGS).map(function (o) {
    return '<button type="button" class="chip" data-org="' + o[0] + '">' + esc(o[1]) + "</button>";
  }).join("");
  var catSel = document.getElementById("cat");
  catSel.innerHTML = '<option value="all">세부 분야 전체</option>' + CATS.map(function (c) {
    return '<option value="' + esc(c) + '">' + esc(c) + "</option>";
  }).join("");

  function isFiltered() {
    return state.q.trim() !== "" || state.fam !== "all" || state.cat !== "all" || state.org !== "all" ||
      state.upd || state.mit || state.feat || state.w || state.nw;
  }

  function syncControls() {
    famBox.querySelectorAll(".chip").forEach(function (b) { b.setAttribute("aria-pressed", String(b.dataset.fam === state.fam)); });
    orgBox.querySelectorAll(".chip").forEach(function (b) { b.setAttribute("aria-pressed", String(b.dataset.org === state.org)); });
    document.querySelectorAll("#legend button").forEach(function (b) { b.setAttribute("aria-pressed", String(b.dataset.fam === state.fam)); });
    catSel.value = state.cat;
    document.getElementById("q").value = state.q;
    document.getElementById("t-upd").checked = state.upd;
    document.getElementById("t-mit").checked = state.mit;
    document.getElementById("t-feat").checked = state.feat;
    document.getElementById("t-w").checked = state.w;
    document.getElementById("t-new").checked = state.nw;
    document.getElementById("sort").value = state.sort;
    document.getElementById("reset-btn").hidden = !isFiltered();
    document.querySelectorAll("th[data-key]").forEach(function (th) {
      var k = th.dataset.key, s = state.sort;
      var on = k === s || (k === "size" && (s === "size_desc" || s === "size_asc"));
      if (!on) th.removeAttribute("aria-sort");
      else th.setAttribute("aria-sort", s === "size_asc" || s === "name_asc" ? "ascending" : "descending");
    });
  }

  function pass(d) {
    if (state.fam !== "all" && d.fam !== state.fam) return false;
    if (state.cat !== "all" && d.category !== state.cat) return false;
    if (state.org !== "all" && d.orgk !== state.org) return false;
    if (state.upd && !d.isUpd) return false;
    if (state.mit && !d.is_mit) return false;
    if (state.feat && !d.featured) return false;
    if (state.w && !d.weights_bytes) return false;
    if (state.nw && !d.is_new) return false;
    if (state.q) {
      var terms = state.q.toLowerCase().split(/\s+/).filter(Boolean);
      for (var t = 0; t < terms.length; t++) if (d.hay.indexOf(terms[t]) < 0) return false;
    }
    return true;
  }

  function nullsLast(a, b, dir) {
    if (a == null && b == null) return 0;
    if (a == null) return 1;
    if (b == null) return -1;
    return dir * (a < b ? -1 : a > b ? 1 : 0);
  }
  function cmpName(a, b) {
    var la = a.name.toLowerCase(), lb = b.name.toLowerCase();
    return la < lb ? -1 : la > lb ? 1 : a.name < b.name ? -1 : a.name > b.name ? 1 : 0;
  }
  var SORTS = {
    cat: function (a, b) {
      return a.catIdx - b.catIdx || (b.featured - a.featured) || nullsLast(a.stars, b.stars, -1) || cmpName(a, b);
    },
    size_desc: function (a, b) { return nullsLast(a.weights_bytes, b.weights_bytes, -1) || nullsLast(a.stars, b.stars, -1); },
    size_asc: function (a, b) { return nullsLast(a.weights_bytes, b.weights_bytes, 1) || nullsLast(a.stars, b.stars, -1); },
    params_desc: function (a, b) { return nullsLast(a.params, b.params, -1) || nullsLast(a.stars, b.stars, -1); },
    stars_desc: function (a, b) { return nullsLast(a.stars, b.stars, -1); },
    pushed_desc: function (a, b) { return nullsLast(a.pushed, b.pushed, -1); },
    name_asc: cmpName
  };

  /* ---------- table ---------- */
  function badges(d) {
    var out = [];
    if (d.featured) out.push('<span class="b feat">대표 추천</span>');
    if (d.added_in === "2026-11") out.push('<span class="b added" title="2026년 11월 개정판에 새로 추가">11월 추가</span>');
    else if (d.updated_in === "2026-11") out.push('<span class="b rev" title="2026년 11월 개정판에서 새 세대·정보 갱신">11월 갱신</span>');
    if (d.is_mit) out.push('<span class="b mit">MIT</span>');
    if (d.is_new && d.added_in !== "2026-11" && d.updated_in !== "2026-11") out.push('<span class="b" title="2025년 하반기 이후 공개·개정">신규</span>');
    if (d.gated) out.push('<span class="b" title="Hugging Face에서 이용 신청 후 내려받기">신청제</span>');
    if (d.gh && d.gh.archived) out.push('<span class="b" title="저장소가 보관 처리되어 더 이상 갱신되지 않음">보관됨</span>');
    if (d.gh && d.gh.gone) out.push('<span class="b" title="GitHub 저장소가 열리지 않음(404). 별과 날짜는 마지막으로 잰 값">저장소 닫힘</span>');
    return out.length ? '<div class="badges">' + out.join("") + "</div>" : "";
  }
  function paramsCell(d) {
    if (!d.params_ko) return '<span class="muted">—</span>';
    return '<span class="v" title="' + (d.params ? d.params.toLocaleString("ko-KR") + "개" : "") + '">' + esc(d.params_ko) + "</span>" +
      '<span class="src">' + esc(SRC_SHORT[d.params_src] || d.params_src || "") + "</span>";
  }
  function sizeCell(d) {
    if (d.weights_bytes) {
      var pct = Math.max(3, Math.min(100, (Math.log10(d.weights_bytes) - 6) / 6 * 100));
      return '<span class="v">' + esc(d.weights) + "</span>" +
        '<span class="bar" aria-hidden="true"><i style="width:' + pct.toFixed(1) + "%;background:var(--" + d.fam + ')"></i></span>' +
        '<span class="src">' + esc(SRC_SHORT[d.size_src] || d.size_src || "") + "</span>";
    }
    var repo = d.gh && d.gh.repo_kb ? fmtBytes(d.gh.repo_kb * 1000) : "";
    return '<span class="muted">—</span>' + (repo ? '<span class="src">코드 ' + esc(repo) + "</span>" : "");
  }
  function tierCell(d) {
    if (!d.tier) return '<span class="muted">—</span>';
    return '<span class="tier t' + TIERS.indexOf(d.tier) + '">' + esc(d.tier) + "</span>";
  }
  function detail(d) {
    var parts = [];
    if (d.variants && d.variants.length) {
      var li = d.variants.map(function (v) {
        var meta = [v.params_ko, v.size, v.gated ? "신청제" : ""].filter(Boolean).join(" · ");
        var vUrl = safeUrl(v.url);
        var vOpen = vUrl ? '<a href="' + esc(vUrl) + '" target="_blank" rel="noopener">' : "<a>";
        return "<li>" + vOpen + esc(v.id) + "</a><span>" + esc(meta || "—") + "</span></li>";
      }).join("");
      var extraBits = [];
      if (d.n_ckpt) extraBits.push("첫 번째 저장소에 체크포인트 " + d.n_ckpt + "벌, 가중치 합계 " + d.repo_weights_total);
      else if (d.pipeline) extraBits.push("본체·텍스트 인코더·VAE를 합친 파이프라인 용량");
      if (d.hf_downloads) extraBits.push("HF 최근 30일 다운로드 " + d.hf_downloads.toLocaleString("ko-KR") + "회");
      var extra = extraBits.length ? '<p class="muted" style="margin-top:6px">' + esc(extraBits.join(" · ")) + "</p>" : "";
      parts.push("<div><h4>Hugging Face 모델 파일</h4><ul class=\"vlist\">" + li + "</ul>" + extra + "</div>");
    }
    if (d.gh) {
      var g = d.gh, bits = [];
      if (g.repo_kb) bits.push("코드 " + fmtBytes(g.repo_kb * 1000));
      if (g.stars != null) bits.push("★ " + g.stars.toLocaleString("ko-KR"));
      if (g.license) bits.push(g.license === "NOASSERTION" ? "라이선스 별도 표기" : g.license);
      var since = g.created_at ? "저장소 개설 " + g.created_at.slice(0, 7) : "";
      parts.push('<div><h4>코드 저장소</h4><p>' + (g.gone ? "<span>" : "<a" + linkAttrs(g.url) + ">") + "github.com/" + esc(g.full_name) +
        (g.gone ? "</span> · 지금은 열리지 않아요" : "</a>") + '<br><span class="mono">' + esc(bits.join(" · ")) + "</span>" + (since ? "<br>" + esc(since) : "") + "</p></div>");
    }
    var memo = [];
    if (d.note) memo.push(esc(d.note));
    if (d.size_src === "공식 문서" && safeUrl(d.size_ref)) memo.push("<a" + linkAttrs(d.size_ref) + ">용량 근거</a>");
    if (safeUrl(d.ref)) memo.push("<a" + linkAttrs(d.ref) + ">논문·공식 페이지</a>");
    if (d.released) memo.push("공개 " + esc(d.released));
    if (memo.length) parts.push("<div><h4>메모</h4><p>" + memo.join(" · ") + "</p></div>");
    return '<div class="dgrid">' + parts.join("") + "</div>";
  }

  var tbody = document.getElementById("rows");
  function render() {
    syncControls();
    writeUrlState();
    document.querySelector("table").classList.toggle("grouped", state.sort === "cat");
    var list = items.filter(pass).sort(SORTS[state.sort]);
    document.getElementById("count").textContent = list.length + " / " + items.length + "종";
    if (!list.length) {
      tbody.innerHTML = '<tr><td colspan="8" class="empty">조건에 맞는 모델이 없습니다. 거르기 조건을 풀어 보세요.<br><button type="button" class="reset-btn" data-empty-reset="1">모든 필터 초기화</button></td></tr>';
    } else {
      var html = [], lastCat = null, catCount = {};
      if (state.sort === "cat") list.forEach(function (d) { catCount[d.category] = (catCount[d.category] || 0) + 1; });
      list.forEach(function (d) {
        if (state.sort === "cat" && d.category !== lastCat) {
          lastCat = d.category;
          html.push('<tr class="cat-break"><td colspan="8"><h3><i style="background:var(--' + d.fam + ')"></i>' + esc(d.category) +
            "<small>" + catCount[d.category] + "종</small></h3></td></tr>");
        }
        var ex = !!open[d.i];
        html.push('<tr class="row" id="m-' + d.i + '" data-i="' + d.i + '" tabindex="0" aria-expanded="' + ex + '" aria-controls="d-' + d.i + '">' +
          '<td class="c-name"><div class="name">' + esc(d.name) + '</div><div class="org">' + esc(d.org) + "</div>" + badges(d) + "</td>" +
          '<td class="c-cat"><span class="cat"><i style="background:var(--' + d.fam + ')"></i>' + esc(d.category) + "</span></td>" +
          '<td class="c-use">' + esc(d.use) + "</td>" +
          '<td class="num" data-label="파라미터">' + paramsCell(d) + "</td>" +
          '<td class="num" data-label="모델 파일">' + sizeCell(d) + "</td>" +
          '<td data-label="실행 규모">' + tierCell(d) + "</td>" +
          '<td class="num" data-label="GitHub ★">' + (d.stars == null ? '<span class="muted">—</span>' : esc(fmtStars(d.stars))) + "</td>" +
          '<td class="num" data-label="최근 커밋">' + (d.pushed ? esc(d.pushed.slice(0, 10)) : '<span class="muted">—</span>') + "</td></tr>" +
          '<tr class="detail" id="d-' + d.i + '"' + (ex ? "" : " hidden") + '><td colspan="8">' + detail(d) + "</td></tr>");
      });
      tbody.innerHTML = html.join("");
    }
    dimChart();
  }

  function resetAll() {
    Object.assign(state, DEFAULTS);
    render();
  }

  function toggleRow(tr) {
    var i = +tr.dataset.i, det = document.getElementById("d-" + i);
    open[i] = !open[i];
    tr.setAttribute("aria-expanded", String(open[i]));
    det.hidden = !open[i];
  }
  tbody.addEventListener("click", function (e) {
    if (e.target.closest("[data-empty-reset]")) { resetAll(); return; }
    if (e.target.closest("a")) return;
    var tr = e.target.closest("tr.row");
    if (tr) toggleRow(tr);
  });
  tbody.addEventListener("keydown", function (e) {
    var tr = e.target.closest("tr.row");
    if (tr && e.target === tr && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); toggleRow(tr); }
  });

  famBox.addEventListener("click", function (e) { var b = e.target.closest(".chip"); if (b) { state.fam = b.dataset.fam; state.cat = "all"; render(); } });
  orgBox.addEventListener("click", function (e) { var b = e.target.closest(".chip"); if (b) { state.org = b.dataset.org; render(); } });
  catSel.addEventListener("change", function () { state.cat = catSel.value; if (state.cat !== "all") state.fam = FAM_OF[state.cat] || "pred"; render(); });
  document.getElementById("q").addEventListener("input", function (e) { state.q = e.target.value; render(); });
  [["t-upd", "upd"], ["t-mit", "mit"], ["t-feat", "feat"], ["t-w", "w"], ["t-new", "nw"]].forEach(function (p) {
    document.getElementById(p[0]).addEventListener("change", function (e) { state[p[1]] = e.target.checked; render(); });
  });
  document.getElementById("sort").addEventListener("change", function (e) { state.sort = e.target.value; render(); });
  document.getElementById("reset-btn").addEventListener("click", resetAll);
  document.querySelectorAll("th[data-key] button").forEach(function (btn) {
    btn.addEventListener("click", function () {
      var k = btn.parentNode.dataset.key;
      if (k === "size") state.sort = state.sort === "size_desc" ? "size_asc" : "size_desc";
      else state.sort = state.sort === k ? "cat" : k;
      render();
    });
  });

  document.addEventListener("keydown", function (e) {
    var tag = document.activeElement && document.activeElement.tagName;
    if (e.key === "/" && tag !== "INPUT" && tag !== "TEXTAREA" && tag !== "SELECT") {
      e.preventDefault();
      document.getElementById("q").focus();
    } else if (e.key === "Escape" && document.activeElement === document.getElementById("q")) {
      state.q = "";
      render();
      document.getElementById("q").blur();
    }
  });

  /* ---------- spectrum chart ---------- */
  var svg = document.getElementById("sp"), tip = document.getElementById("tip"), wrapEl = document.getElementById("sp-wrap");
  var NS = "http://www.w3.org/2000/svg";
  var W = 1180, L = 92, R = 22, TOP = 40, LANE = 96, AX = 30, H = TOP + LANE * FAMS.length + AX;
  svg.setAttribute("viewBox", "0 0 " + W + " " + H);
  function X(b) { return L + (Math.min(12, Math.max(6, Math.log10(b))) - 6) / 6 * (W - L - R); }
  function el(tag, attrs, text) {
    var n = document.createElementNS(NS, tag);
    for (var k in attrs) n.setAttribute(k, attrs[k]);
    if (text != null) n.textContent = text;
    svg.appendChild(n);
    return n;
  }
  var legend = document.getElementById("legend");
  legend.innerHTML = FAMS.map(function (f) {
    var n = items.filter(function (d) { return d.fam === f[0] && d.weights_bytes; }).length;
    return '<li><button type="button" data-fam="' + f[0] + '"><i style="background:var(--' + f[0] + ')"></i>' +
      esc(f[1]) + ' <span class="mono muted">' + n + "</span></button></li>";
  }).join("");
  legend.addEventListener("click", function (e) {
    var btn = e.target.closest("button[data-fam]");
    if (!btn) return;
    state.fam = state.fam === btn.dataset.fam ? "all" : btn.dataset.fam;
    state.cat = "all";
    render();
  });

  var yEnd = TOP + LANE * FAMS.length;
  for (var t = 0; t < TIERS.length; t++) {
    var x0 = X(TIER_EDGES[t]), x1 = X(TIER_EDGES[t + 1]);
    el("rect", { x: x0, y: TOP - 26, width: x1 - x0, height: yEnd - TOP + 26, fill: t % 2 ? "var(--band-b)" : "var(--band-a)" });
    el("text", { x: (x0 + x1) / 2, y: TOP - 10, "text-anchor": "middle", class: "band-l" }, TIERS[t]);
  }
  var TICKS = [[1e6, "1 MB"], [1e7, "10 MB"], [1e8, "100 MB"], [1e9, "1 GB"], [1e10, "10 GB"], [1e11, "100 GB"], [1e12, "1 TB"]];
  TICKS.forEach(function (tk) {
    var x = X(tk[0]);
    el("line", { x1: x, x2: x, y1: TOP, y2: yEnd, stroke: "var(--line)", "stroke-width": 1, "stroke-dasharray": "2 3" });
    el("text", { x: x, y: yEnd + 19, "text-anchor": tk[0] === 1e12 ? "end" : tk[0] === 1e6 ? "start" : "middle", class: "tick" }, tk[1]);
  });
  el("line", { x1: L, x2: W - R, y1: yEnd, y2: yEnd, stroke: "var(--ink-3)", "stroke-width": 1 });

  var dots = {}, withW = items.filter(function (d) { return d.weights_bytes; });
  FAMS.forEach(function (f, li) {
    var top = TOP + LANE * li, cy = top + LANE / 2;
    if (li) el("line", { x1: L, x2: W - R, y1: top, y2: top, stroke: "var(--line-2)", "stroke-width": 1 });
    el("text", { x: 14, y: cy + 4, class: "lane-l", fill: "var(--" + f[0] + ")" }, f[1]);
    var placed = [], r = 5.2, step = 9.0;
    withW.filter(function (d) { return d.fam === f[0]; })
      .sort(function (a, b) { return a.weights_bytes - b.weights_bytes; })
      .forEach(function (d) {
        var x = X(d.weights_bytes), y = cy;
        for (var k = 0; k < 13; k++) {
          var off = k === 0 ? 0 : Math.ceil(k / 2) * step * (k % 2 ? -1 : 1);
          var cand = cy + off;
          if (cand < top + r + 3 || cand > top + LANE - r - 3) continue;
          var hit = false;
          for (var p = 0; p < placed.length; p++) {
            var dx = placed[p][0] - x, dy = placed[p][1] - cand;
            if (dx * dx + dy * dy < (2 * r + 1) * (2 * r + 1)) { hit = true; break; }
          }
          if (!hit) { y = cand; break; }
          y = cand;
        }
        placed.push([x, y]);
        var c = el("circle", { cx: x.toFixed(1), cy: y.toFixed(1), r: r, fill: "var(--" + f[0] + ")", stroke: "var(--surface)", "stroke-width": 1.4,
          tabindex: 0, role: "button", "aria-label": d.name + " " + d.weights });
        c.dataset.i = d.i;
        dots[d.i] = c;
      });
  });
  if (withW.length) {
    var lo = withW.reduce(function (a, b) { return a.weights_bytes <= b.weights_bytes ? a : b; });
    var hi = withW.reduce(function (a, b) { return a.weights_bytes >= b.weights_bytes ? a : b; });
    document.getElementById("sp-h").textContent = fmtBytes(lo.weights_bytes) + "에서 " + fmtBytes(hi.weights_bytes) + "까지";
    [[lo, "start", 10], [hi, "end", -10]].forEach(function (a) {
      var c = dots[a[0].i];
      el("text", { x: +c.getAttribute("cx") + a[2], y: +c.getAttribute("cy") - 10, "text-anchor": a[1], class: "ann" },
        a[0].name.split(" (")[0] + " · " + a[0].weights);
    });
  }

  function dimChart() {
    var vis = {};
    items.forEach(function (d) { if (pass(d)) vis[d.i] = 1; });
    Object.keys(dots).forEach(function (i) { dots[i].classList.toggle("dim", !vis[i]); });
  }
  function showTip(c) {
    var d = items[+c.dataset.i], wr = wrapEl.getBoundingClientRect(), cr = c.getBoundingClientRect();
    tip.innerHTML = esc(d.name) + "<span>" + esc(d.weights) + "</span>";
    tip.hidden = false;
    var rawLeft = cr.left - wr.left + wrapEl.scrollLeft + cr.width / 2;
    var halfW = tip.offsetWidth / 2 + 8;
    var maxLeft = wrapEl.scrollWidth - halfW;
    var clamped = Math.max(halfW, Math.min(maxLeft, rawLeft));
    tip.style.left = clamped + "px";
    tip.style.top = (cr.top - wr.top) + "px";
  }
  function jumpTo(i) {
    if (!pass(items[i])) { Object.assign(state, DEFAULTS); }
    open[i] = true;
    render();
    var tr = document.getElementById("m-" + i);
    if (!tr) return;
    var reduce = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    tr.scrollIntoView({ behavior: reduce ? "auto" : "smooth", block: "center" });
    tr.classList.add("flash");
    setTimeout(function () { tr.classList.remove("flash"); }, 1800);
    tr.focus({ preventScroll: true });
  }
  svg.addEventListener("pointerover", function (e) { if (e.target.tagName === "circle") showTip(e.target); });
  svg.addEventListener("pointerout", function (e) { if (e.target.tagName === "circle") tip.hidden = true; });
  svg.addEventListener("focusin", function (e) { if (e.target.tagName === "circle") showTip(e.target); });
  svg.addEventListener("focusout", function () { tip.hidden = true; });
  svg.addEventListener("click", function (e) { if (e.target.tagName === "circle") { tip.hidden = true; jumpTo(+e.target.dataset.i); } });
  svg.addEventListener("keydown", function (e) {
    if (e.target.tagName === "circle" && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); tip.hidden = true; jumpTo(+e.target.dataset.i); }
  });

  render();
})();
