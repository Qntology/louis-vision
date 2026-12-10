# louis-vision

> **Tier 1 통합 비전 엔진** — Zero-Net / Zero-DB / Zero-UI / Zero-SAM3.1 · 100% air-gapped
> Tier 2-B 앱 2종(`apps/louis` 문서 자동화, `apps/vision` XR · 로봇 시뮬레이터)과 공용 UI(`apps/shared-ui`)를 함께 담은 저장소입니다.

- 저장소: <https://github.com/Qntology/louis-vision> · 라이선스: Apache-2.0
- 3-Repo 구성: **premium-discount**(Tier 0, 순수 평가 · 통계 · 커널) → **louis-vision**(Tier 1 + Tier 2-B) ← **logis-center**(Tier 2-A 제품)
- 최신 Tier 0 핀: `premium-discount` rev `c5564f4d38643d9f7709e72b88f1025f8bf63756` (루트 `Cargo.toml` `[workspace.dependencies]` 기준)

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
    end
    subgraph T2["Tier 2-B · apps (제외된 별도 workspace)"]
        LOUIS["apps/louis · louis-docs"]
        VIS["apps/vision · vision-sandbox"]
        UI["apps/shared-ui (정적 UI)"]
    end
    PD --> K --> C --> S --> P --> R
    C --> A
    R --> LOUIS
    P --> LOUIS
    S --> VIS
    A --> VIS
    UI --> LOUIS
    UI --> VIS
    L1 -.-> LC["logis-center (Tier 2-A)"]
```

- 루트 workspace(`Cargo.toml`)는 `crates/lv-*` 11개만 멤버로 가집니다. `apps/louis`, `apps/vision`은 `exclude` 되어 있어 네트워크 · DB · UI 의존성이 Tier 1로 새지 않습니다.
- 의존 방향은 단방향입니다. Tier 1은 Tier 0만 git rev로 고정해 사용하고, 평가 · holdout 시나리오를 거꾸로 참조하지 않습니다.

## 2. Tier 1 크레이트 (`crates/`)

| Layer | 크레이트 | 역할 (소스 `//!` · `Cargo.toml` 기준) |
|---|---|---|
| 0 | `lv-kernels` | `premium-discount-cpu-kernels`(PackedW NR=32 FMA GEMM, streaming attention, q8 dot 등) 재노출 + GELU-tanh, chroma/morph dilation, 1-hop halo max-pool, 5×5 24-bit Census + SGBM DP 집계 |
| 0 | `lv-sds` | `premium-discount-sds` 파사드(`audit`, `geometry`, `temporal`), seed tree, Blockies-Haring, 선택 기능 `granite-ttm`(Granite TTM-R3 Candle 예측기) |
| 1 | `lv-core` | 5-backend 디바이스 프로브, Residency(Coexist/Pinned), SigLIP2(4 프로파일 + SparsePass + EpochWatch), Gemma4 멀티모달 비전 타워, 2-phase VLM OcrEngine + Halo1Hop, Qwen3.5, FlashMask, Wan VACE, vocab trim, qcache, calibration |
| 2 | `lv-screen` | 화면 비전 · 가상 이벤트 카메라: WGSL/CPU 로그-휘도 센서, ROI polar flow tracker, NaFlex patchifier + 토스트 redaction, perforate(2D/3D), AnchorBank, privacy-epoch 취소형 screen reader, ring zeroize |
| 2 | `lv-doc` | 2D 문서 · 도면 비전 + 하이브리드 AST 문서 I/O: ZZD1 delta, TitleBlock invariant, 3-way crop, Value Grounding, `.hwp`/`.hwpx`/`.docx`/`.xlsx`/`.csv`/Hangul `.pdf` → `DocIr`, `WriterGuard` + `.docx`/`.hwpx` 빌더 |
| 2 | `lv-spatial` | 3D 스테레오 · 라이브 XR: 1:2:4 멀티레이트 피라미드, 8-path Census-SGBM, StereoSpatialTier(FastTick / MetricGrasp / SandboxLive), OpenCV-exact mask_ops, empty-sandbox Z-Keying, TIPSv2 단안 fallback, egoexo 공분산 융합 |
| 2.5 | `lv-planar` | 3D→2D 미터법 homography 브리지: ActiveReadabilityGate, 3×3 unwarp, `lv-doc`/`lv-screen` 라우팅(`lv-doc`은 `default-features = false`로만 연결), 3D privacy quad zeroize, H⁻¹ + egoexo 3D 앵커링 |
| 3 | `lv-router` | 로컬 vault 암호(X25519 + ChaCha20-Poly1305 + 8-shard XOR RAM split + BIP-39), CounterKiosk lock, CacheAccessMode Residency router, cross-app coord |
| 3 | `lv-domain` | 7개 docs 도메인 팩(`construction_settle`, `rnd_audit`, `insolvency_legal`, `finance_3way`, `claims_med`, `ra_qa_esg`, `safety_hr`) + PowerPlant(KKS)/AiDataCenter(DCIM) 모드, `LOUIS_ENGINE=rules` 빠른 경로, 오프라인 `premium-discount-eval` 자가 채점, 물류/무역/조달/감사 도메인 모듈 |
| 3 | `lv-agent` | 5-Gate 승인 엔진, AutomationPolicy, 한국어 fact-locking, lock-free staged inference(`Prepare → Infer → Commit`), SQL guard, 선언형 interlock |
| – | `lv-avatar` | 통합 아바타 코어(`apps/vision` XR Stage · raon-zena 공유): glTF/VRM 1.0/URDF 컴파일러, SolidCraft 스펙, ChibiKit atlas, Zena 로봇 forge, Keith Haring 무대 댄서(`HaringDancerRig`), 한글 · 영어 viseme 타임라인 |

### 주요 Cargo features

| 크레이트 | features |
|---|---|
| `lv-core` | `cuda` · `rocm` · `vulkan` · `metal` · `flash-attn` · `turbo-quant` (기본값 없음) |
| `lv-doc` | 기본 `docs-io`; `html-pug`, `hwp-writer`, GPU 백엔드 전달 |
| `lv-screen` | GPU 백엔드 4종 (기본값 없음) |
| `lv-spatial` | 기본 `granite-ttm`; GPU 백엔드, `flash-attn`, `turbo-quant` |
| `lv-planar` | 기본 `domain`; `screen`, GPU 백엔드 |
| `lv-router` | 기본 `planar-2d`; `spatial-3d`, `spatial-planar` |
| `lv-sds` | `granite-ttm` |

## 3. Tier 2-B 앱

### `apps/louis` — `louis-docs` (문서 자동화)

air-gapped 문서 자동화 도구(Tauri `src-tauri` 포함, 별도 workspace). 모듈: `audit`, `eval_nn`, `nl_query`, `overlay`, `sql_guard`, `vault_lan`, `watcher`, `workflow`, `field_3d`.

- features: `hwp-writer`(기본), `html-pug`, `field-3d`, `local-lancedb`, `cuda`/`rocm`/`vulkan`/`metal`
- 바이너리: `louis-docs`, `docs_synth_mcp`, `lv_accel_probe`, `nn_docs_eval`
- 통합 테스트: `tests/docs_nn_scenarios.rs`, `tests/xr_stage_and_cargo_nn.rs`
- UI: `ui/` (`index.html`, `field-lens.html`, 정적 css/js)

### `apps/vision` — `vision-sandbox` (XR 라이브 엔진 + 로봇 시뮬레이터)

100% air-gapped 60fps 콘서트/방송 XR 라이브 엔진(`calibration`, `interlock`, `live_loop`, `mask_bridge`, `rig_capture`, `sandbox_stereo`, `show_io`, `dmx_engine`, `jelly_stage`, `stage_render`)과 `noto-sandbox`에서 통합된 시뮬레이터 crate 6종(`sandbox-core`, `-world`, `-search`, `-quest`, `-runtime`, `-data`), Tauri v2 데스크톱 앱(`src-tauri`), 로컬 웹 콘솔(`web-console`), 비디오 sidecar(`sidecar/video_sidecar.py`), 정적 UI(`ui/`)로 구성됩니다. 자세한 내용은 [`apps/vision/README.md`](apps/vision/README.md), [`apps/vision/ui/README.md`](apps/vision/ui/README.md), [`apps/vision/data/README.md`](apps/vision/data/README.md) 참고.

### `apps/shared-ui` — 공용 정적 UI

`tokens.css`, `widgets.css`, 위젯(`star-widget`, `pairing-modal`), JS 모듈(`omni-bar`, `bridge-client`, `model-vault`, `blockies-haring`, `window-geom`, ...), 14개 언어 i18n(`ar cs de en es fr it ja ko nl pt ru th zh zh-tw`), 단위/Playwright 테스트(`tests/`).

## 4. 보조 디렉터리

| 경로 | 내용 |
|---|---|
| `tools/distill/` | 증류 · 양자화 파이프라인(Python): Wan2.2-A14B 5-wave 듀얼 전문가 teacher 피라미드, Wan2.1 증류, Qwen3.5 KoPSD, TIPSv2 patch head, VHA knots kmix 병합, RX 6600 로컬 증류 · HF 패키징, MI300X VACE |
| `scripts/` | 데모/검증 영상 · XR 프레임 검증 스크립트(`.py`, `.mjs`) — Haring 비교 영상, v18 통합 데모, 댄서 각도 검증 등 |
| `.github/scripts/` | `verify-pins.py`, `check_deny_toml.py`, `release_seal.py` (CI 게이트) |
| `docs/` | [`LOUIS_VISION_INTEGRATED_PLAN.md`](docs/LOUIS_VISION_INTEGRATED_PLAN.md) 통합 개발 · 기획 개선안 |
| `SyntheticData/` | 합성 데이터 · 평가 코퍼스 설명 ([`SyntheticData/README.md`](SyntheticData/README.md)) |
| `artifacts/` | 생성된 비교 영상 등 산출물 (git 미추적분 포함) |
| `deny.toml` | Tier 1 금지 크레이트 목록(`reqwest`, `ureq`, `hyper`, `tokio`, `async-std`, `tungstenite`, `lancedb`, `sqlx`, `tauri`, `wry`, `tao`, `webrtc`, `premium-discount-mcp`, `sammie-*` 등) |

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
python .github/scripts/release_seal.py --split diag --diag-apps   # apps/vision · shared-ui 통합 점검 포함

# 앱 (각자 별도 workspace)
cargo check -j 1 --manifest-path apps/louis/Cargo.toml  --all-targets
cargo check -j 1 --manifest-path apps/vision/Cargo.toml --workspace --all-targets
cargo run   -j 1 --manifest-path apps/vision/Cargo.toml -p vision-sandbox -- --selftest
cargo run   -j 1 --manifest-path apps/vision/Cargo.toml -p sandbox-runtime --example serve
```

`apps/vision/`에는 백엔드별 헬퍼 스크립트(`build_*`, `check_*`, `dev_*`, `serve_*`, `test_*`: `cpu` · `cuda` · `rocm` · `vulkan` · `metal`)와 `fetch_solidcraft.{bat,ps1,sh}`가 있습니다. 모델 가중치(`models/`), LanceDB(`data/lance/`), SDS ledger(`data/runtime/`), 테스트 로그는 `.gitignore` 대상입니다.

### CI (`.github/workflows/ci.yml`)

1. Tier 1 핀 검증 → 2. `deny.toml` 금지 목록 감사 → 3. Tier 1 diag 게이트 → 4. Tier 2 holdout **Release Seal**(CI 전용, 게이트 리포트 `gate_report.json` 업로드)

> **Holdout 봉인 (Rule 7)** — 개발 중에는 `--split diag`만 사용합니다. holdout 분할과 `--release-seal`은 CI의 최종 1회 실행 전용이며 로컬에서 실행하거나 그 결과로 튜닝하지 않습니다.

## 6. 최근 변경 (git log 기준)

| PR | 내용 |
|---|---|
| #35 | Wan2.2-A14B 5-wave 듀얼 전문가 teacher 피라미드 증류 + norm-equalized F64 merge |
| #34 | Tier 0 `premium-discount` 핀을 `c5564f4d`로 동기화 |
| #33 | 4-tier Wan 피라미드 quantizer, 3D perforation, K12 stage kernel, Track 1 RX6600 번들 (`lv-core`, `lv-screen`, `lv-spatial`) |
| #32 | Tier 1 FlashMask-3 · kmix DP + 2-Tier ROCm 합성 증류 + HF 패키저 |
| #31 | RX 6600 Vulkan DGL 영상 엔진 + 통합 22-bone Haring 댄스 아키텍처 |
| #30 | 2-Tier XR 영상 생성 아키텍처, JFA RGBAD, VirtualObb, UI-29..UI-34 감사 |
| #28–#29 | XR Stage v2.1 조명/DMX/Z-keying, `lv-avatar` 통합, Haring V2 rig cascade 가드 |

## 7. 불변 규칙 (3-Repo 공통, `CLAUDE.md` / `AGENTS.md`)

1. **직렬 실행** — `CARGO_BUILD_JOBS=1`, `--test-threads=1`, `debug = 0`, 디스크 ≥ 10 GB
2. **Tier 순도** — `lv-*`와 `sandbox-core/src/act`는 Zero-Net / Zero-DB / Zero-Async(`deny.toml`), 평가 · holdout 역참조 0건. `lv-planar → lv-doc`는 `default-features = false`
3. **호환성** — `DocsDomainPack::ALL.len() == 7`, 고정 `required_fields()` 21개, `stage6_nn` 시그니처 불변
4. **Zero-digit 정부 ID** — `[RRN_REDACTED]`, `[MYNUMBER_REDACTED]`, `[AADHAAR_REDACTED]`만 출력
5. **네트워크 격리** — 합성 MCP(`:8787`, `:8788`, `:0`)는 `127.0.0.1` / `::1`만, show/mobile WebRTC는 RFC1918 사설망만 허용
6. **Zero-npm 정적 UI** — CDN/npm/inline script 금지, `HaringDancerRig` 내부 순도 ≥ 99.5%, `#000000` 외곽선 누출 0 px, 부유 모션 tick ≥ 4
7. **Holdout 봉인** — Session 6 `--release-seal` 전 holdout 실행 금지
8. **게이트 완화 금지** — assertion · 허용오차를 약화하지 않고, 기존 미커밋 변경은 백업 후 hunk 단위 병합

## 8. 관련 저장소

- [`Qntology/premium-discount`](https://github.com/Qntology/premium-discount) — Tier 0 순수 평가 · 통계 · 커널 라이브러리
- [`sungu-che/logis-center`](https://github.com/sungu-che/logis-center) — Tier 2-A 커머스 · 무역 · 물류 제품 (`louis-vision` 핀 사용)
- [`Qntology/candle-rocm-vulkan`](https://github.com/Qntology/candle-rocm-vulkan) — ROCm/Vulkan candle 포크 (rev 고정)
