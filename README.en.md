<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/brand/hero-dark.svg">
  <img src=".github/brand/hero-light.svg" alt="University and Lab AI Models Atlas. 210 open AI models, measured for what they do and how big they are. The 128 models with weight files are stacked as dots on a log scale of file size, and the 82 code-only models sit apart as empty rings. The amber dot is the largest, GLM-5.3 at 328 GB." width="100%">
</picture>

# University and Lab AI Models Atlas

[![CI](https://github.com/wndi1130-dot/univ-ai-models-atlas/actions/workflows/boteye.yml/badge.svg)](https://github.com/wndi1130-dot/univ-ai-models-atlas/actions/workflows/boteye.yml)

Universities like MIT, KAIST and Stanford, plus public and corporate labs, publish a lot of AI models on GitHub and Hugging Face. When I went looking, I kept getting stuck on two questions: what is this model for, and is it small enough to run on my machine? So I collected 210 of them in 11 fields and measured parameter counts, model file sizes, GitHub stars and last commits straight from the public APIs. Everything lives on one page. The page itself is in Korean.

[Open the atlas](https://wndi1130-dot.github.io/univ-ai-models-atlas/) · [Raw data JSON](data/models.json) · [Agent index llms.txt](llms.txt) · [한국어](README.md)

## By the numbers

| | |
|---|---|
| Models | 210. The first edition (2026-09-11) had 167 |
| Measured on | 2026-11-29 |
| Model file size | Measured for 128 models, from 207 KB (GPUDrive) up to 328 GB (GLM-5.3) |
| Code only | 82 models have no downloadable or public weights |
| CI | The 2026-12-24 run on `main` passed 31 Rust tests and all 76 URL check cases |

The fields fall into four groups. Names below are the Korean labels used on the page.

| Group | Fields |
|---|---|
| 예측 (Forecasting) | 시계열·표 데이터 예측 (time series and tabular) · 금융·경제 예측 (finance and economics) · 날씨·기후·환경 (weather, climate, environment) · 건강·의료 예측 (health and medicine) · 인간 행동·사회 시뮬레이션 (human behavior and social simulation) |
| 과학 (Science) | 생명과학(단백질·DNA·세포) (life science: proteins, DNA, cells) · 화학·신소재 (chemistry and materials) |
| 세계·로봇 (Worlds and robots) | 월드 모델·영상 예측 (world models and video prediction) · AI 훈련 환경·시뮬레이터 (training environments and simulators) · 로봇 AI (robotics) |
| 도구 (Tools) | 범용 AI 도구·경량화 (general tools and compression) |

## Try it

Open the [atlas](https://wndi1130-dot.github.io/univ-ai-models-atlas/) in any browser. You can filter by field, search by name, lab or use, and sort by file size, stars or last commit. Press `/` to jump to search and `Esc` to clear it. The 링크 복사 (copy link) button copies a URL with your current filters.

If you only want the data, grab the JSON:

```bash
curl -sL https://wndi1130-dot.github.io/univ-ai-models-atlas/data/models.json -o models.json
```

To rebuild the page you need Rust (stable). This command regenerates everything from `data/models.json` without touching the network:

```bash
cargo run --release --manifest-path tools/atlas-sync/Cargo.toml -- \
  render --data data/models.json --html index.html --js data/models.js --llms llms.txt
```

The `sync` command that re-measures through the APIs, and the other subcommands, are covered in [docs/atlas-sync.md](docs/atlas-sync.md) (Korean).

## How the page gets built

```mermaid
flowchart LR
  API[GitHub · Hugging Face API] -- sync --> J[data/models.json]
  J -- render --> H[index.html]
  J -- render --> M[data/models.js]
  J -- render --> L[llms.txt]
```

`data/models.json` is the only source. The pre-rendered table in `index.html`, the browser data in `data/models.js` and the agent index `llms.txt` are all generated from it. CI runs `render` again and fails if any of those three committed files differs from the data. It also uses BotEye to check that a crawler with JavaScript off can still read the table.

## Limits

- The numbers are a snapshot from 2026-11-29. Stars and commit dates keep moving after that.
- Only 78 models have a parameter count. The rest are blank.
- Most sizes come from Hugging Face. For 15 models the size is copied from official documentation.
- The atlas only describes models. Check each original repository's license and terms before you use one.

## More

- [docs/atlas-sync.md](docs/atlas-sync.md): subcommands of the measuring tool, tokens, and what CI checks
- [docs/changelog-2026-11.md](docs/changelog-2026-11.md): the 43 models added in the November edition and what was fixed

## License

The atlas text and code are under the [MIT License](LICENSE). Each model follows its own license, recorded in `gh.license` in `data/models.json` and in its original repository.

<sub>Made by [Gwijebi](https://wndi1130-dot.github.io/).</sub>
