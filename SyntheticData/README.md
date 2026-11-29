# 업무 문서 N:N 합성 데이터 (v1)

logis-center `SyntheticData/relational` 과 같은 방식으로, 회사 4곳(ko · en · ja · de)의 업무 문서 200건이 같은 번호로 엮인 세계를
만들고 louis-vision 의 실제 전처리(`lv_doc::docs::parse_docs_bytes` → `sanitize_doc_ir` → `lv_domain::formats::classify_domain_2depth`
→ `extract_domain_facts`)와 자연어 검색(`InMemoryHybridIndex` + `nl_query`)을 구간별로 잽니다. 정답은 세계에서 계산하고 하네스에는 주지
않습니다. 예전 말뭉치(19개 도메인 · 3,008건)는 질의의 50.0 % 가 정답 문서 번호를 그대로 담고 검색 필터를 정답 칸에서 넣어 시나리오를
검증할 수 없어 지웠습니다(2026-11-28).

```
relational/            생성기 · 채점기 (Python, reportlab + Windows 글꼴)
  lang.py              데이터 언어 4 · 질의 언어 12, 라벨(필드마다 두 꼴) · 서식 제목 · 날짜 · 금액 표기, 라벨 이동 탐침 동의어
  world.py             세계: 회사마다 50건 — 계약 · 기성 청구 · 지급 확인 / 연구 협약 · 집행명세 / 회생채권 신고 · 채권자 목록 /
                       발주 · 입고 · 계산서 / 보험 청구 · 심사 / 성적서 · CBAM / 작업허가 · 근로시간 (7개 팩 16개 서식)
  render.py            서식 파일: xlsx · pdf · docx · hwpx · xml · mhtml · html · xls(위장 HTML), 배치 변형 12종
  queries.py           N:N 질의 14틀 × (진단 회사 + 확인 회사) × 12개 언어 = 336
  generate_relational.py  생성 (--check 바이트 재현, --label-shift 탐침 세트, holdout 은 --release-seal 없이 거부)
  make_plans.py        구간별 계획 *_plan.jsonl
  score_relational.py  채점 (분류 · 필드 · 필수 21종 · 번호 · 대표 금액 / MRR · R@10 · R@all · Hit@1 · nDCG)
  sds_crosscheck.py    SDS 추적 축 AUC · 원장 = 추적 합
diag/                  diag 세계 (시드 20260501): docs/<회사>/ · records.jsonl · queries.jsonl · manifest.jsonl · entities.json · plans/
  runs/<회차>/         실행 결과 (git 무시): *_results.jsonl · *_sds_trace.jsonl · sds/<원장>.json · *_score.json
diag-shift/            라벨 이동 탐침 (git 무시, --label-shift 로 다시 만듦)
improvement_log.jsonl  개선 로그: 변경마다 한 줄 — 실패(현상 · 위치) → 수정 → 탐침 → 전후 수치 · SDS → 건드리지 않은 것과 이유
```

## 구간과 파일

| 구간 | 계획 (`diag/plans/`) | 결과 · SDS 추적 (`diag/runs/<회차>/`) | 원장 |
| --- | --- | --- | --- |
| 전처리 | `extract_plan.jsonl` (경로 · 확장자만) | `extract_results.jsonl` · `extract_sds_trace.jsonl` | `sds/extract.json` |
| 검색 저장소(store 팔) | `store_plan.jsonl` (정답 필드) | — (검색 때 색인) | — |
| 검색 | `search_{diag,check}_plan.jsonl` (질의 글만) | `search_<분할>_<팔>_results.jsonl` · `…_sds_trace.jsonl` | `sds/search.json` |

계획 한 줄 = 결과 한 줄 = SDS 추적 한 줄(같은 id). 원장은 premium-discount-sds `Ledger` 이고, 추적 줄의 축 값 합과 같아야 합니다.
검색은 store 팔(정답 필드로 색인 — 추출 오류와 떼어 검색만)과 extract 팔(추출 결과로 색인 — 앱의 E2E)을 함께 잽니다.

## 돌리는 법

```bash
cd SyntheticData/relational
python generate_relational.py && python generate_relational.py --check && python make_plans.py
cd ../../apps/louis && CARGO_BUILD_JOBS=1 CARGO_PROFILE_DEV_DEBUG=0 cargo build --bin nn_docs_eval -j 1 && cd ../..
D=SyntheticData/diag; R=$D/runs/r1
target/debug/nn_docs_eval extract --root $D --plan $D/plans/extract_plan.jsonl --out $R/extract_results.jsonl --trace $R/extract_sds_trace.jsonl --sds $R/sds
target/debug/nn_docs_eval search --root $D --plan $D/plans/search_diag_plan.jsonl --index-extract $R/extract_results.jsonl \
  --out $R/search_diag_extract_results.jsonl --trace $R/search_diag_extract_sds_trace.jsonl --sds $R/sds
python SyntheticData/relational/score_relational.py extract $D $R/extract_results.jsonl
python SyntheticData/relational/score_relational.py search $D $R/search_diag_extract_results.jsonl
python SyntheticData/relational/sds_crosscheck.py $D $R
```

`--no-relation` 은 질의 해석 없이 엔진 순위만 씁니다(r0 기준선). 결과 파일에 이미 있는 id 는 건너뛰니 새로 잴 때는 출력 폴더를 비웁니다.
개발 중에는 diag 만 씁니다. holdout(시드 20261126)은 Session 6 의 `--release-seal` 한 번뿐입니다(Rule 7).

## 결과 (diag, 2026-11-28)

| 지표 | r0 (기준선) | r1 | 라벨 이동 탐침 (r1) |
| --- | --- | --- | --- |
| 팩 분류 | 0.430 | 1.000 | 1.000 |
| 필드 (1,328) | 0.009 | 1.000 | 0.715 |
| 필수 필드 21종 (360) | 0.000 | 1.000 | 0.081 |
| 문서 번호 | 0.000 | 1.000 | 0.800 |
| 검색 진단 E2E MRR · R@10 | 0.512 · 0.728 | 0.948 · 0.958 | 0.599 · 0.728 |
| 검색 확인 E2E MRR · R@10 | 0.411 · 0.714 | 0.949 · 0.988 | 0.607 · 0.741 |
| 검색 진단 store MRR · R@10 | 0.413 · 0.762 | 0.946 · 0.952 | — |

고친 것과 근거는 `improvement_log.jsonl` 에 있습니다. 요약: 문서 제목으로 서식 판별(분류), 라벨-값 쌍 · 4개 언어 라벨 사전 · 값 정규화
(추출, `crates/lv-domain/src/fields.rs`), 12개 언어 질의 해석 + 공유 키 1 ~ 2단 관계 순위(검색, `apps/louis/src/nl_query.rs`).

## 한계

- 내가 만든 데이터이고 라벨 사전 · 질의 명사 사전도 같은 사람이 썼습니다. r1 의 1.000 은 낙관적이며, 사전에 없는 라벨로 바꾼 탐침에서
  필수 필드가 0.081 로 떨어집니다. 다음 회차 과제는 처음 보는 라벨의 의미 맞춤입니다.
- 확인 집합은 다른 회사 사례일 뿐 같은 질의 틀 · 같은 라벨 어휘라, 틀 · 어휘에 맞춘 것인지는 가려 주지 못합니다.
- 밀집 성분은 가중치 없는 `OfflineHybridEmbedder` 입니다(EmbeddingGemma 가중치가 없어). 번역된 제품명을 묻는 T12 는 E2E MRR 0.278 그대로입니다.
- hwp(HWP 5.0 바이너리) 서식은 아직 없습니다.
