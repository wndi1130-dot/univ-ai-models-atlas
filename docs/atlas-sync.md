# atlas-sync 쓰는 법

`tools/atlas-sync`는 Rust로 만든 명령줄 도구임. GitHub·Hugging Face 공개 API로 항목을 다시 재고, 그 값을 `index.html`·`data/models.js`·`llms.txt`에 써 넣음. 원본은 늘 `data/models.json` 하나이고 나머지 셋은 여기서 뽑아냄.

## 하위 명령

| 명령 | 하는 일 |
|---|---|
| `validate` | `data/models.json`의 형식만 검사함 |
| `render` | 네트워크 없이 `data/models.json`에서 HTML 표(210행, JSON-LD 포함), `data/models.js`, `llms.txt`를 다시 만듦 |
| `sync` | API로 별 수·커밋·용량을 다시 잰 뒤 위 파일들까지 고쳐 씀 |
| `inject` | 옛 방식대로 HTML 안에 JSON을 통째로 넣음 |
| `merge` | `--base` 원본에 `--bundle` 추가분(예: `data/additions_2026_11.json`)을 합침 |

`sync`는 `GH_TOKEN`(없으면 `GITHUB_TOKEN`)을 읽음. 토큰이 있으면 GitHub API를 시간당 5,000번까지 부를 수 있음. 측정이 하나도 성공하지 못하면 파일을 건드리지 않고 멈춤. `--date YYYY-MM-DD`로 기준일을 직접 줄 수도 있음.

## 명령 예

```bash
# 단위 시험과 린트
cargo fmt --manifest-path tools/atlas-sync/Cargo.toml --check
cargo clippy --manifest-path tools/atlas-sync/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path tools/atlas-sync/Cargo.toml

# GitHub·HF API로 다시 재고 SSR HTML / data/models.js / llms.txt에 반영 (GH_TOKEN을 두면 시간당 5,000회)
cargo run --release --manifest-path tools/atlas-sync/Cargo.toml -- \
  sync --data data/models.json --html index.html --js data/models.js --llms llms.txt

# 네트워크 없이 data/models.json에서 사전 렌더링 HTML(210종 표 + JSON-LD @graph), data/models.js, llms.txt만 다시 만듦
cargo run --release --manifest-path tools/atlas-sync/Cargo.toml -- \
  render --data data/models.json --html index.html --js data/models.js --llms llms.txt
```

## CI가 보는 것

`.github/workflows/boteye.yml`이 `main` 푸시와 PR마다 다음을 돌림.

1. `cargo fmt`, `cargo clippy`, `cargo test`, `validate`
2. `render`를 다시 돌린 뒤 `git diff --exit-code`로 커밋된 `index.html`·`data/models.js`·`llms.txt`가 데이터와 같은지 확인
3. `node tools/url_parity_check.mjs`로 Rust 쪽 `is_safe_http_url`과 JS 쪽 `safeUrl`이 같은 URL을 같게 판정하는지 확인
4. BotEye로 자바스크립트 없이 읽어도 `KAIST`, `MIT`, `Stanford`, `Chronos-2`, `KORMo-10B`가 보이는지 확인
