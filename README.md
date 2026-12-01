# 대학·연구소 AI 모델 도감 (2026.11 개정판)

MIT·KAIST·스탠퍼드를 비롯한 세계 대학·공공연구소·기업 연구소가 GitHub·Hugging Face에 공개한 오픈소스 AI 모델 **210종**의 용도, 파라미터 수, 모델 파일 용량, 실행 규모, GitHub 별 수와 최근 커밋을 공개 API로 직접 실측해 분야별로 정리한 인터랙티브 도감입니다.

- **라이브 웹 도감 (GitHub Pages):** https://wndi1130-dot.github.io/univ-ai-models-atlas/
- **원본 데이터 (JSON):** [`data/models.json`](./data/models.json)
- **에이전트 색인 (`llms.txt`):** [`llms.txt`](./llms.txt) *(단일 진실 원천 `data/models.json`에서 결정론적 컴파일)*
- **실측 기준일:** `2026-11-29` *(초판 `2026-09-11` 167종 → 개정판 `2026-11-29` 210종)*

## 수록 분야 (11개 세부 분야 · 4개 묶음)

| 묶음 | 세부 분야 |
|---|---|
| 예측 | 시계열·표 데이터 예측 · 금융·경제 예측 · 날씨·기후·환경 · 건강·의료 예측 · 인간 행동·사회 시뮬레이션 |
| 과학 | 생명과학(단백질·DNA·세포) · 화학·신소재 |
| 세계·로봇 | 월드 모델·영상 예측 · AI 훈련 환경·시뮬레이터 · 로봇 AI |
| 도구 | 범용 AI 도구·경량화 |

## 2026-11-29 개정 내역 (9/11 → 11/29)

- **신규 43종 추가:**
  - **로봇·월드 모델·시뮬레이터:** MIT Han Lab `PEAR`, KAIST `FRED`, NVIDIA `Cosmos 3`, BAAI `Innata-0-ACWM`·`UniVLA`, Shanghai AI Lab `InternW0`, Meta FAIR `SCALE4D`, Ai2 `RoboTracker`, Unitree `UnifoLM-WLA`, Linux Foundation·DeepMind·NVIDIA `Newton`, `MuJoCo Warp`, Argon Robotics `Alloy`
  - **시계열·표·금융:** Mistral `Timestral`, IBM `Granite PatchTST-FM-r2`, Tsinghua `Timer-S1`, INRIA `TabICL`, AI4Finance `FinRobot`·`FinRL-DeepSeek`
  - **기후·생명과학·신소재·의료·사회:** Ai2 `ACE2.5-ERA5`, NVIDIA `Earth-2 Atlas`·`HealDA v2`·`StormScope`·`BioReason-Pro 2`, Columbia `OpenFold 3`, UW `RFdiffusion 2`, HuggingFaceBio `Carbon-X`, Harvard `CASCADE`, `EVA (RNA)`, Microsoft `MatterSim`·`UserLM-2.0`, Orbital Materials `Orb-v3 / OrbMol`, Imperial College `CheMeleon`, Stanford `Merlin`, Google `MedGemma`, InclusionAI `LingSante-3.1-flash`·`LingSante-Pulse`, MIT `OmniSapiens`
  - **범용 도구·오픈 연구 모델:** KAIST `KORMo-10B`, Stanford `Marin`, Ai2 `Bolmo`·`OpenScholar`, Microsoft `OptiMind-RL`, MIT Han Lab `DC-Gen`
- **기존 항목 갱신 및 오류 수정:**
  - `TabPFN v3.5`, `LFM3`, `Apertus v1.5`, `AIFS 2.0`, `Toto 2.0`, `OlmoEarth v1.2`, `MolmoAct2`, `AgentSociety 2` 최신 변형 반영
  - 초판에서 `STORM`(Stanford OVAL)에 `Stormer`(UCLA 기후 모델) 가중치가 잘못 연결됐던 오류 및 `CogVideoX` 중복 변형 수정
  - 전 항목 GitHub ★·최근 커밋·라이선스·Hugging Face 용량/다운로드 전수 재측정
- **UI 개선:** 라이트/다크 테마 수동 전환, 필터·정렬 공유 링크 복사, `11월판 신규·갱신` 필터, 단축키(`/` 검색 · `Esc` 해제), 범례 클릭 필터링

## 데이터 재실측 및 빌드 (Rust CLI)

이 저장소에는 GitHub·Hugging Face API에서 전수 실측하고 `index.html`에 안전하게 주입하는 Rust CLI(`tools/atlas-sync`)가 포함되어 있습니다.

```bash
# 단위 시험 및 린트
cargo fmt --manifest-path tools/atlas-sync/Cargo.toml --check
cargo clippy --manifest-path tools/atlas-sync/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path tools/atlas-sync/Cargo.toml

# 최신 GitHub·HF API 재실측 및 SSR HTML / data/models.js / llms.txt 반영 (GH_TOKEN 설정 시 시간당 5,000회 허용)
cargo run --release --manifest-path tools/atlas-sync/Cargo.toml -- \
  sync --data data/models.json --html index.html --js data/models.js --llms llms.txt

# 로컬 data/models.json에서 사전 렌더링 HTML(210종 시맨틱 테이블 + JSON-LD @graph), data/models.js, llms.txt만 결정론적 재생성
cargo run --release --manifest-path tools/atlas-sync/Cargo.toml -- \
  render --data data/models.json --html index.html --js data/models.js --llms llms.txt
```
