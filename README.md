# louis-vision

> **Tier 1 통합 비전 엔진** — Zero-Net / Zero-DB / Zero-UI / Zero-SAM3.1 · 100% air-gapped
> Tier 2-B 앱 2종(`apps/louis` 문서 자동화, `apps/vision` XR · 로봇 시뮬레이터)과 공용 UI(`apps/shared-ui`)를 함께 담은 저장소입니다.

- 저장소: <https://github.com/Qntology/louis-vision> · 라이선스: Apache-2.0
- 3-Repo 구성: **premium-discount**(Tier 0, 순수 평가 · 통계 · 커널) → **louis-vision**(Tier 1 + Tier 2-B) ← **logis-center**(Tier 2-A 제품)
- Tier 0 핀: `premium-discount` rev `e153760bcf681fdf55b4e59f555132c9e8334b3d` (루트 `Cargo.toml` `[workspace.dependencies]` 기준)

---

## 1. 아키텍처 한눈에 보기

```mermaid
flowchart TD
    PD["Tier 0 · premium-discount<br/>(eval · sds · nms · quant · cpu-kernels · distill ...)"]
    subgraph L1["Tier 1 · louis-vision/crates (Zero-Net / Zero-DB / Zero-Async)"]
        K["L0 lv-kernels · lv-sds"]
        C["L1 lv-core"]
        S["L2 lv-screen · lv-doc · lv-spatial"]
        P["L2.5 lv-planar"]
        R["L3 lv-router · lv-domain · lv-agent"]
        A["lv-avatar"]
        M["lv-solidcraft → lv-physics"]
    end
    subgraph T2["Tier 2-B · apps (제외된 별도 workspace)"]
        LOUIS["apps/louis · louis-docs"]
        VIS["apps/vision · vision-sandbox"]
        UI["apps/shared-ui (정적 UI)"]
    end
    PD --> K --> C --> S --> P --> R
    K --> A
    M -. 선택 .-> A
    M --> VIS
    R --> LOUIS
    P --> LOUIS
    S --> VIS
    R --> VIS
    A --> VIS
    UI --> LOUIS
    L1 -.-> LC["logis-center (Tier 2-A)"]
```

- 루트 workspace(`Cargo.toml`)는 `crates/lv-*` 13개만 멤버로 가집니다. `apps/louis`, `apps/vision`은 `exclude` 되어 있어 네트워크 · DB · UI 의존성이 Tier 1로 새지 않습니다.
- 의존 방향은 단방향입니다. Tier 1은 Tier 0와 candle 포크만 git rev로 고정해 사용하고, 평가 · holdout 시나리오를 거꾸로 참조하지 않습니다.

## 2. Tier 1 크레이트 (`crates/`)

| Layer | 크레이트 | 역할 (소스 `//!` · `Cargo.toml` 기준) |
|---|---|---|
| 0 | `lv-kernels` | `premium-discount-cpu-kernels`(PackedW NR=32 FMA GEMM, streaming attention, q8 dot 등) 재노출 + GELU-tanh, chroma/morph dilation, 1-hop halo max-pool, 5×5 24-bit Census + SGBM DP 집계 |
| 0 | `lv-sds` | `premium-discount-sds` 파사드(`audit`, `geometry`, `temporal`), seed tree, Blockies-Haring, 선택 기능 `granite-ttm`(Granite TTM-R3 Candle 예측기) |
| 1 | `lv-core` | 5-backend 디바이스 프로브, Residency(Coexist/Pinned), SigLIP2(4 프로파일 + SparsePass + EpochWatch), Gemma4 멀티모달 비전 타워, EmbeddingGemma 2 임베딩(글 · 그림 · 소리를 768차원 벡터로), 2-phase VLM OcrEngine + Halo1Hop, Qwen3.5, Qwen4-Exp PLE, FlashMask, Wan VACE, vocab trim, qcache, calibration |
| 2 | `lv-screen` | 화면 비전 · 가상 이벤트 카메라: WGSL/CPU 로그-휘도 센서, ROI polar flow tracker, NaFlex patchifier + 토스트 redaction, perforate(2D/3D), AnchorBank, privacy-epoch 취소형 screen reader, ring zeroize, WCAG 색 대비, 비전 N:N 증류 전처리(`vision_course_nn`) |
| 2 | `lv-doc` | 2D 문서 · 도면 비전 + 하이브리드 AST 문서 I/O: ZZD1 delta, TitleBlock invariant, 3-way crop, Value Grounding, `.hwp`/`.hwpx`/`.docx`/`.xlsx`/`.xlsm`/`.csv`/`.xml`/Hangul `.pdf`(`html-pug`를 켜면 `.html`/`.mhtml`과 HTML로 저장된 `.xls`도) → `DocIr`. PDF의 글과 표는 쪽마다 나눠 주고(`DocIr::pages`), 엑셀의 날짜 칸은 날짜로 읽는다. 숨은 글자와 위험한 주소를 지우는 `sanitize_doc_ir`, `WriterGuard` + `.docx`/`.hwpx` 빌더 |
| 2 | `lv-spatial` | 3D 스테레오 · 라이브 XR: 1:2:4 멀티레이트 피라미드, 8-path Census-SGBM, StereoSpatialTier(StereoFastTick / StereoMetricGrasp / StereoSandboxLive), OpenCV-exact mask_ops, empty-sandbox Z-Keying, TIPSv2 단안 fallback, egoexo 공분산 융합, 말로 부른 것의 자리 찾기(`locate`, 화면에 그려진 것을 후보로 삼는 `drawn`), RGBADN 부조, 촉각 GPIS |
| 2.5 | `lv-planar` | 3D→2D 미터법 homography 브리지: 읽을 수 있는지 먼저 보는 게이트(`gate`), 3×3 unwarp, `lv-doc`/`lv-screen` 라우팅(`lv-doc`은 `default-features = false`로만 연결), 3D privacy quad zeroize, H⁻¹ + egoexo 3D 앵커링 |
| 3 | `lv-router` | 로컬 vault 암호(X25519 + ChaCha20-Poly1305 + 8-shard XOR RAM split + BIP-39 방식 12단어 복구 문구), CounterKiosk lock, CacheAccessMode Residency router, cross-app coord, 2-phase GPU wave 계획(`wave_scheduler`) |
| 3 | `lv-domain` | 7개 docs 도메인 팩(`construction_settle`, `rnd_audit`, `insolvency_legal`, `finance_3way`, `claims_med`, `ra_qa_esg`, `safety_hr`) + PowerPlant(KKS)/AiDataCenter(DCIM) 모드, `LOUIS_ENGINE=rules` 빠른 경로, 18개 도메인 팩 레지스트리, 사전에 없는 라벨을 뜻으로 읽어 문서 전체를 한 번에 배정(`meaning`), 오프라인 `premium-discount-eval` 자가 채점, 물류/무역/조달/감사 도메인 모듈 |
| 3 | `lv-agent` | 5-Gate 승인 엔진, AutomationPolicy, 한국어 fact-locking, lock-free staged inference(`Prepare → Infer → Commit`), SQL guard, 선언형 interlock |
| – | `lv-avatar` | 통합 아바타 코어(`apps/vision` XR Stage · raon-zena 공유): glTF/VRM 0.x · 1.0/URDF 컴파일러, SolidCraft 스펙, ChibiKit atlas, Zena 로봇 forge, Keith Haring 아바타 메시, 한글 · 영어 viseme 타임라인 |
| – | `lv-solidcraft` | 프로세스 안에서 도는 매개변수 CAD: B-Rep/CSG, 2D 구속 스케치, 테셀레이션, BVH, brick SDF, 질량 특성 (`unsafe` 없음) |
| – | `lv-physics` | 결정적 `f64` 물리: Featherstone ABA, 리프트 · 회전무대의 비관성 힘, GC-XPBD, 외력 추정(ZOH-GMO), PD 게인 조정, 경로 스플라인, 22-bone 스케치 IK (`lv-solidcraft` 사용) |

### 주요 Cargo features

| 크레이트 | features |
|---|---|
| `lv-core` | `cuda` · `rocm` · `vulkan` · `metal` · `flash-attn` · `turbo-quant` (기본값 없음) |
| `lv-doc` | 기본 `docs-io`; `html-pug`, `hwp-writer`, GPU 백엔드 · `flash-attn` · `turbo-quant` 전달 |
| `lv-screen` | GPU 백엔드 4종 (기본값 없음) |
| `lv-spatial` | 기본 `granite-ttm`; GPU 백엔드, `flash-attn`, `turbo-quant` |
| `lv-planar` | 기본 `domain`; `screen`, GPU 백엔드 |
| `lv-router` | 기본 `planar-2d`; `spatial-3d`, `spatial-planar` |
| `lv-sds` | `granite-ttm` (기본값 없음) |
| `lv-avatar` | `solidcraft-inproc` (기본값 없음) |

## 3. Tier 2-B 앱

### `apps/louis` — `louis-docs` (문서 자동화)

air-gapped 문서 자동화 도구(Tauri `src-tauri` 포함, 별도 workspace). 모듈: `audit`, `eval_nn`, `labels`, `nl_query`, `overlay`, `search`, `sql_guard`, `vault_lan`, `watcher`, `workflow`, `field_3d`(feature `field-3d`).

- 문서 열기(`docs_open`): 고른 파일(20 MB까지)을 이 기기 안에서 읽어 서식의 종류, 필드의 값, 같은 번호로 이어진 문서를 보여 줍니다. 주민등록번호처럼 보이는 값은 가립니다.
- 연 문서에서 찾기(`docs_search`): 열어 본 문서를 열두 언어의 말로 묻습니다. 물은 문서와 번호로 이어진 문서를 함께 보여 줍니다.
- 두 기능 모두 이 기기에 EmbeddingGemma 2가 있으면 뜻으로도 읽고, 없으면 사전과 낱말로 읽습니다. 모델을 내려받지는 않습니다.
- features: `hwp-writer`(기본), `html-pug`, `field-3d`, `local-lancedb`, `cuda`/`rocm`/`vulkan`/`metal`
- 바이너리: `louis-desktop`(데스크톱 앱. 위의 문서 열기와 찾기는 여기에 있습니다), `louis-docs`, `docs_synth_mcp`, `lv_accel_probe`, `nn_docs_eval`
- 통합 테스트: `tests/docs_nn_scenarios.rs`, `src-tauri/tests/ui_dual_tauri_e2e.rs`
- UI: `ui/` (`index.html`, `studio.html`, `field-lens.html`, `mobile.html`, 정적 css/js)

### `apps/vision` — `vision-sandbox` (XR 라이브 엔진 + 로봇 시뮬레이터)

100% air-gapped 60fps 콘서트/방송 XR 라이브 엔진(`vision-sandbox` 패키지: `calibration`, `interlock`, `live_loop`, `mask_bridge`, `rig_capture`, `sandbox_stereo`, `show_io`, `dmx_engine`, `jelly_stage`, `stage_render`, `haring_fit`)과 `noto-sandbox`에서 통합된 시뮬레이터 crate 6종(`sandbox-core`, `-world`, `-search`, `-quest`, `-runtime`, `-data`), 게임 규칙 crate `sandbox-game`, 벤치마크 연결 프로그램 `bench-adapter`, Tauri v2 데스크톱 앱(`src-tauri`), 로컬 웹 콘솔(`web-console`), 비디오 sidecar(`sidecar/video_sidecar.py`), 정적 UI(`ui/`)로 구성됩니다. 자세한 내용은 [`apps/vision/README.md`](apps/vision/README.md), [`apps/vision/ui/README.md`](apps/vision/ui/README.md), [`apps/vision/data/README.md`](apps/vision/data/README.md) 참고.

데스크톱 앱에서 할 수 있는 것 가운데 새로 더한 것:

- **그림에서 찾기**(`find_on_picture`): 그림을 올리고 찾을 것을 말로 적으면 가장 비슷한 자리를 표시합니다. EmbeddingGemma 2와 조밀 패치 헤드가 있어야 합니다.
- **스스로 놀기**(`game_play`): 월드 프로파일을 `minecraft_like`로 만들면 놀이꾼이 일인칭 그림만 보고 13단 마일스톤을 오릅니다. 그래픽카드용으로 빌드했고(`cuda`/`rocm`/`vulkan`/`metal`) EmbeddingGemma 2가 있으면 프로그램에 든 배운 눈으로, 없으면 색 규칙으로 봅니다.
- **마지막까지 살아남기**(`battle_play`): `battleground` 프로파일은 줄어드는 안전구역에서 봇 99명과 겨루는 섬입니다. 놀이꾼은 1024×576 그림과 32 kHz 스테레오 소리만 받고 키와 마우스로 답합니다. 놀이꾼의 눈과 귀는 프로그램 안의 작은 가중치라 따로 받을 모델이 없습니다. 봇의 난이도를 고르거나, 비행기에서 뛰어내려 시작하는 긴 판(`official_like`)을 고를 수 있습니다.

데스크톱 앱은 월드를 만들기 전에 필수 모델을 요구합니다. 두 게임도 같습니다. EmbeddingGemma 2, 조밀 패치 헤드, Granite TTM, TIPSv2(두 카메라로 깊이를 재면 필요 없음)이며, 앱의 받기 버튼을 누르면 Hugging Face의 고정 커밋에서 내려받아 크기와 SHA-256을 확인합니다. 모델 없이는 "촉각·블라인드 모드"로만 시작할 수 있습니다. 창 없는 `lines`에는 이 관문이 없습니다.

두 게임은 직접 만든 가벼운 게임입니다. 다른 게임의 그림 · 소리 · 지도를 담지 않고, 다른 게임에 이어지지도 않습니다. 규칙과 명령은 [`apps/vision/docs/SANDBOX_GAME.md`](apps/vision/docs/SANDBOX_GAME.md)에 있습니다(`minecraft_like` 편).

- features(`vision-sandbox`): `planar-xr`, `cuda`/`rocm`/`vulkan`/`metal` (기본값 없음)
- 바이너리: `vision-sandbox`, `vision-sandbox-app`(데스크톱), `lines`(창 없는 앱: 한 줄에 명령 하나, 답 하나), `nn_vision_eval`, `louis-vision-bench-adapter`
- 통합 테스트: `tests/xr_stage_and_cargo_nn.rs`, `tests/sim_realspec_fov_nn.rs`, `tests/haring_silhouette_iou_gate.rs`, crate마다의 `tests/`

### `apps/shared-ui` — 공용 정적 UI

`apps/louis`의 화면이 씁니다. `apps/vision`은 자기 `ui/`를 따로 가집니다.

`tokens.css`, `widgets.css`, 위젯(`star-widget`, `pairing-modal`), JS 모듈(`omni-bar`, `bridge-client`, `model-vault`, `blockies-haring`, `window-geom`, `skin-terms`, ...), 15개 언어 i18n(`ar cs de en es fr it ja ko nl pt ru th zh zh-tw`), 단위/Playwright 테스트(`tests/`).

## 4. 보조 디렉터리

| 경로 | 내용 |
|---|---|
| `tools/distill/` | 증류 · 양자화 파이프라인(Python): Wan2.2-A14B 5-wave 듀얼 전문가 teacher 피라미드, Wan2.1 증류, Qwen3.5 KoPSD, TIPSv2 patch head, VHA knots kmix 병합, RX 6600 로컬 증류 · HF 패키징, MI300X VACE, 비전 N:N 합성 증류의 과적합 격리(`ess_guarded_knots_ties.py`), 거친 말을 가리는 헤드(`safety_*.py`), 놀이꾼의 눈과 귀(`column_reader.py`, `island_eye*.py`, `battle_*.py`) |
| `contracts/` | 비전 N:N 증류 계약 `vision_nn_distill_v1.json`과 검사 프로그램 |
| `scripts/` | 데모/검증 영상 · XR 프레임 검증 스크립트(`.py`, `.mjs`) — Haring 비교 영상, v18 · v21 · v22 통합 데모, 댄서 각도 검증, Haring 실루엣 회귀 등 |
| `.github/scripts/` | `verify-pins.py`, `check_deny_toml.py`, `release_seal.py` (CI 게이트) |
| `docs/` | [`LOUIS_VISION_INTEGRATED_PLAN.md`](docs/LOUIS_VISION_INTEGRATED_PLAN.md) 통합 개발 · 기획 개선안 |
| [`HARNESS.md`](HARNESS.md) | 벤치마크 하네스에서 이 저장소가 맡은 단계, N:N 시나리오, 실패를 주고받는 법 |
| `SyntheticData/` | 회사 4곳의 업무 문서 200건이 같은 번호로 엮인 합성 세계와 생성기 · 채점기 ([`SyntheticData/README.md`](SyntheticData/README.md)) |
| `artifacts/` | 생성된 데모 · 검증 영상, 대표 화면, 평가 보고 |
| `deny.toml` | Tier 1 금지 크레이트 목록(`reqwest`, `ureq`, `hyper`, `tokio`, `async-std`, `tungstenite`, `lancedb`, `sqlx`, `tauri`, `wry`, `tao`, `webrtc`, `premium-discount-mcp`, `sammie-*`, `rhwp` 등) |

## 5. 빌드 · 검증

> **Rule 1 (직렬 실행)** — 빌드 전 여유 디스크 ≥ 10 GB 확인. 항상 `CARGO_BUILD_JOBS=1`, `-j 1`, 테스트는 `--test-threads=1`, `CARGO_PROFILE_DEV_DEBUG=0`.

```powershell
$env:CARGO_BUILD_JOBS = "1"; $env:CARGO_PROFILE_DEV_DEBUG = "0"

# Tier 1 workspace 확인 / 테스트 (CPU)
cargo check -j 1 --workspace
cargo test  -j 1 --workspace -- --test-threads=1

# GPU 백엔드 (lv-core 등으로 전달)
cargo check -j 1 -p lv-core --features vulkan   # cuda | rocm | metal 도 동일

# 핀 · 순도 검증
python .github/scripts/verify-pins.py --tier all      # 또는 --all
python .github/scripts/check_deny_toml.py

# 개발용 diag 게이트 (seed 20260501)
python .github/scripts/release_seal.py --split diag
python .github/scripts/release_seal.py --split diag --diag-apps   # apps/vision · shared-ui 통합 점검 포함 (Node 20, 옆 폴더의 premium-discount 필요)

# 앱 (각자 별도 workspace. apps/vision 의 sandbox-data 는 LanceDB 빌드에 protoc 필요)
cargo check -j 1 --manifest-path apps/louis/Cargo.toml  --workspace --all-targets
cargo check -j 1 --manifest-path apps/vision/Cargo.toml --workspace --all-targets
cargo run   -j 1 --manifest-path apps/vision/Cargo.toml -p vision-sandbox -- --selftest
cargo run   -j 1 --manifest-path apps/vision/Cargo.toml -p sandbox-runtime --example serve   # 로컬 웹 화면. 그림에서 찾기와 스스로 놀기는 데스크톱 앱에서만
```

`apps/vision/`에는 백엔드별 헬퍼 스크립트(`build_*`, `check_*`, `dev_*`, `serve_*`, `test_*`: `cpu` · `cuda` · `rocm` · `vulkan` · `metal`)와 `fetch_solidcraft.{bat,ps1,sh}`가 있습니다. 모델 가중치(`models/`), LanceDB(`data/lance/`), SDS ledger(`data/runtime/`), 테스트 로그는 `.gitignore` 대상입니다.

### CI (`.github/workflows/ci.yml`)

- `tier1-pr` (`main` · `feat/**` 푸시와 `main`으로 가는 PR마다): 1. 핀 검증 → 2. `deny.toml` 금지 목록 감사 → 3. 고정한 버전의 premium-discount 받기(shared-ui 창 시험용) → 4. diag 게이트(`--split diag --diag-apps`)
- `tier2-release-seal` (손으로 실행할 때만, `tier1-pr` 통과 뒤): Tier 2 holdout **Release Seal**(CI 전용, 게이트 리포트 `gate_report.json` 업로드)

Tier 0 핀을 올릴 때는 루트와 앱들(`src-tauri` 포함)의 `Cargo.toml`, `verify-pins.py`의 `EXPECTED_PD_REV`를 함께 바꿉니다.

> **Holdout 봉인 (Rule 7)** — 개발 중에는 `--split diag`만 사용합니다. holdout 분할과 `--release-seal`은 CI의 최종 1회 실행 전용이며 로컬에서 실행하거나 그 결과로 튜닝하지 않습니다.

## 6. 최근 변경 (git log 기준)

| PR | 내용 |
|---|---|
| #59–#61 | `battleground`: 총알 · 부위 · 방어구 · 치료 · 차 · 낙하산이 있는 규칙, 이층집과 창문, 소리가 문으로 새는 방, 난이도별 봇, 기다리지 않는 판, 프로그램에 든 빠른 눈과 귀, 앱의 그림에서 찾기 |
| #57–#58 | 바깥 그림에서 자리 찾기, 배운 칸 판독기를 프로그램에 넣기, 글과 그림의 벡터를 설정마다 견주는 예제, Tier 0 핀 `e153760b` |
| #55–#56 | PDF의 쪽 지키기, 엑셀 날짜 칸, 워드 · 한글 · CSV에서 잃던 글, 숨긴 주소와 "Data:" 라벨 가르기 |
| #52–#54 | 앱에서 연 문서를 말로 찾기, 스스로 놀기(`game_play`), 처음 보는 라벨을 뜻으로 읽기, `HARNESS.md` |
| #45–#51 | `sandbox-game`의 `minecraft_like` 13단, 벤치마크 연결 프로그램, 배운 눈의 놀이꾼, 핀 · CI 정리 |
| #41–#44 | 비전 N:N 합성 증류 계약(LV-VNN)과 과적합 격리, 핀 정리 |
| #36–#40 | `lv-solidcraft` · `lv-physics`, 5인 댄서 타임라인 v2.1, 영상 sidecar와 라우터의 루프백 연결, 실내 휴머노이드 · 지게차 협업, Haring 실루엣 게이트, 문서 N:N 게이트 |
| #28–#35 | Wan 피라미드 양자화와 Wan2.2-A14B 증류, FlashMask-3 · kmix, 2-Tier XR 영상 생성, XR Stage v2.1, `lv-avatar` 통합 |

## 7. 불변 규칙 (3-Repo 공통)

1. **직렬 실행** — `CARGO_BUILD_JOBS=1`, `--test-threads=1`, `debug = 0`, 디스크 ≥ 10 GB
2. **Tier 순도** — `lv-*`와 `sandbox-core/src/act`는 Zero-Net / Zero-DB / Zero-Async(`deny.toml`), 평가 · holdout 역참조 0건. `lv-planar → lv-doc`는 `default-features = false`
3. **호환성** — `DocsDomainPack::ALL.len() == 7`, 고정 `required_fields()` 21개, `stage6_nn` 시그니처 불변
4. **Zero-digit 정부 ID** — `[RRN_REDACTED]`, `[MYNUMBER_REDACTED]`, `[AADHAAR_REDACTED]`만 출력. 앱 화면의 필드는 `●`로 가림
5. **네트워크 격리** — 라우터 · MCP · 영상 sidecar(`:8787`, `:8788`, `:8789`, `:0`)는 `127.0.0.1` / `::1`만, show/mobile WebRTC는 RFC1918 사설망만 허용. `apps/vision` 데스크톱 앱은 예외로, 사용자가 버튼을 누르면 Hugging Face에서 모델을 받습니다
6. **Zero-npm 정적 UI** — CDN/npm/inline script 금지, `HaringDancerRig` 내부 순도 ≥ 99.5%, `#000000` 외곽선 누출 0 px, 부유 모션 tick ≥ 4
7. **Holdout 봉인** — Session 6 `--release-seal` 전 holdout 실행 금지
8. **게이트 완화 금지** — assertion · 허용오차를 약화하지 않고, 기존 미커밋 변경은 백업 후 hunk 단위 병합

## 8. 관련 저장소

- [`Qntology/premium-discount`](https://github.com/Qntology/premium-discount) — Tier 0 순수 평가 · 통계 · 커널 라이브러리
- [`Qntology/logis-center`](https://github.com/Qntology/logis-center) — Tier 2-A 커머스 · 무역 · 물류 제품 (`louis-vision` 핀 사용)
- [`Qntology/candle-rocm-vulkan`](https://github.com/Qntology/candle-rocm-vulkan) — ROCm/Vulkan candle 포크 (rev 고정)
- [`Qntology/benchmark`](https://github.com/Qntology/benchmark) — 세 프로젝트를 함께 재는 하네스
