<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/brand/hero-dark.svg">
  <img src=".github/brand/hero-light.svg" alt="대학·연구소 AI 모델 도감. 공개 AI 모델 210종의 쓰임과 크기를 실측함. 가중치 파일이 있는 128종을 용량의 로그 눈금 위에 점으로 쌓고, 코드만 공개된 82종은 빈 고리로 따로 모았음. 호박색 점은 가장 큰 GLM-5.3(328 GB)임." width="100%">
</picture>

# 대학·연구소 AI 모델 도감

[![CI](https://github.com/wndi1130-dot/univ-ai-models-atlas/actions/workflows/boteye.yml/badge.svg)](https://github.com/wndi1130-dot/univ-ai-models-atlas/actions/workflows/boteye.yml)

MIT·KAIST·스탠퍼드 같은 대학과 공공·기업 연구소가 GitHub와 Hugging Face에 풀어 둔 AI 모델을 찾다 보니 어디에 쓰는 건지, 내 컴퓨터에서 돌아갈 크기인지부터 알기 어려웠음. 그래서 210종을 골라 11개 분야로 나누고, 파라미터 수와 모델 파일 용량, GitHub 별 수와 최근 커밋을 공개 API로 직접 재서 한 페이지에 모았음.

[웹 도감 열기](https://wndi1130-dot.github.io/univ-ai-models-atlas/) · [원본 데이터 JSON](data/models.json) · [에이전트용 색인 llms.txt](llms.txt) · [English](README.en.md)

## 숫자로 보면

| | |
|---|---|
| 수록 | 210종. 초판(2026-09-11)은 167종이었음 |
| 잰 날 | 2026-11-29 |
| 모델 파일 용량 | 128종만 쟀음. 가장 작은 건 GPUDrive(207 KB), 가장 큰 건 GLM-5.3(328 GB)임 |
| 코드만 공개 | 82종은 내려받을 수 있는 가중치가 없음 |
| CI | 2026-12-24 `main` 실행에서 Rust 시험 31개와 URL 판정 대조 76건이 모두 통과했음 |

11개 분야는 다시 네 묶음으로 나눴음.

| 묶음 | 세부 분야 |
|---|---|
| 예측 | 시계열·표 데이터 예측 · 금융·경제 예측 · 날씨·기후·환경 · 건강·의료 예측 · 인간 행동·사회 시뮬레이션 |
| 과학 | 생명과학(단백질·DNA·세포) · 화학·신소재 |
| 세계·로봇 | 월드 모델·영상 예측 · AI 훈련 환경·시뮬레이터 · 로봇 AI |
| 도구 | 범용 AI 도구·경량화 |

## 써 보는 법

설치할 건 없고 브라우저로 [웹 도감](https://wndi1130-dot.github.io/univ-ai-models-atlas/)을 열면 됨. 분야로 거르거나 이름·기관·용도로 찾으면 되고, 모델 파일 크기나 별 수, 최근 커밋 순으로 줄 세울 수도 있음. `/`를 누르면 검색창으로 가고 `Esc`를 누르면 풀림. `링크 복사` 단추를 누르면 지금 고른 필터가 담긴 주소가 복사돼서 남에게 그대로 보여 줄 수 있음.

자료만 필요하면 JSON 파일 하나만 받으면 됨.

```bash
curl -sL https://wndi1130-dot.github.io/univ-ai-models-atlas/data/models.json -o models.json
```

자료를 다시 재거나 페이지를 새로 뽑으려면 Rust(stable)가 있어야 함. 네트워크 없이 `data/models.json`에서 페이지만 다시 만드는 명령은 아래와 같음.

```bash
cargo run --release --manifest-path tools/atlas-sync/Cargo.toml -- \
  render --data data/models.json --html index.html --js data/models.js --llms llms.txt
```

API로 다시 재는 `sync`와 나머지 하위 명령은 [docs/atlas-sync.md](docs/atlas-sync.md)에 정리했음.

## 페이지가 만들어지는 과정

```mermaid
flowchart LR
  API[GitHub · Hugging Face API] -- sync --> J[data/models.json]
  J -- render --> H[index.html]
  J -- render --> M[data/models.js]
  J -- render --> L[llms.txt]
```

원본은 `data/models.json` 하나뿐임. 표가 미리 그려진 `index.html`과 화면용 `data/models.js`, 에이전트용 `llms.txt`는 모두 여기서 뽑아냄. CI는 `render`를 다시 돌려서 커밋된 세 파일이 데이터와 한 글자도 다르지 않은지 보고, 자바스크립트를 끈 크롤러에게도 표가 읽히는지 BotEye로 확인함.

## 모자란 점

- 숫자는 2026-11-29에 잰 값임. 별 수와 커밋 날짜는 그 뒤로 계속 바뀜.
- 파라미터 수는 78종만 채워져 있고 나머지는 비어 있음.
- 용량은 대부분 Hugging Face에서 잰 값이고, 15종은 공식 문서에 적힌 값을 옮겼음.
- 여기서는 모델을 소개만 함. 실제로 쓰기 전에 원 저장소의 라이선스와 사용 조건을 꼭 확인해야 함.

## 더 보기

- [docs/atlas-sync.md](docs/atlas-sync.md): 측정 도구의 하위 명령, 토큰, CI가 보는 것
- [docs/changelog-2026-11.md](docs/changelog-2026-11.md): 11월판에서 새로 넣은 43종과 고친 항목

## 라이선스

도감의 글과 코드는 [MIT 라이선스](LICENSE)를 따름. 각 모델의 라이선스는 `data/models.json`의 `gh.license`와 원 저장소를 따름.

<sub>[귀제비](https://wndi1130-dot.github.io/)가 만들었음</sub>
