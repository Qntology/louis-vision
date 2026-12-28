# 하네스: 자식 — 보는 눈 (louis-vision)

부모는 [benchmark/HARNESS.md](https://github.com/Qntology/benchmark/blob/main/HARNESS.md)다. 부모는 문항마다 세 프로젝트에서 알맞은 조합을 골라 풀고 처음 깨진 마디를 찾는다. 이 저장소는 맡은 마디의 실패를 **제 N:N 세계에서 되살려 고친 뒤** 올려 보낸다. 부모와 자식은 같은 일곱 걸음을 걷고, 세 프로젝트는 서로를 쓰는 고리다. 이 문서는 그 자리와 규칙을 정한다. 형제는 [premium-discount](https://github.com/Qntology/premium-discount/blob/main/HARNESS.md)와 [logis-center](https://github.com/Qntology/logis-center/blob/main/HARNESS.md)다.

`loop.py` 명령은 모두 benchmark 저장소의 폴더에서 돌린다. 갈래의 정의와 배운 것은 그곳의 `projects/louis-vision.json`이, 지금 상태는 `python scripts/loop.py show louis-vision.<갈래>`가 답한다.

## 1. 이 저장소의 자리

**보는 눈.** 화면, 문서, 공간을 보고 어디에 무엇이 있는지를 근거와 함께 답하며, 읽을 수 없으면 읽지 않는다.

- **고리의 가운데, 층 1이다.** 아래로는 `premium-discount`의 라이브러리(층 0)를 쓰고, 위로는 `logis-center`와 `premium-discount`의 앱 · 눈 평가기(층 2)가 이 저장소를 쓴다. **`premium-discount`와는 서로를 쓴다:** 이 저장소는 그쪽의 자로 재고, 그쪽은 이 저장소의 눈을 빌려 재고 견준다.
- **글 인코더(`lv-core`)는 세 앱이 함께 쓴다.** `premium-discount`의 뜻과 `logis-center`의 모든 갈래가 여기서 나온 벡터 위에 선다. 오래 어느 갈래의 단계도 아니어서 바뀌어도 아무도 다시 재지 않았다. 이제 갈래 `encode`가 맡는다.
- **빌려준 것의 주인.** 위에서 직접 쓰는 크레이트 가운데 제 갈래가 없는 `lv-kernels`와 `lv-router`는 `encode`에서, `lv-sds`는 `logis-center.fields`에서, `lv-agent`는 `logis-center.search`에서 고장이 드러난다(benchmark의 `projects/louis-vision.json`의 `lends`). 고쳤으면 그 갈래의 세계를 다시 돌린다.
- **두 앱이 서로 만나지 않는다.** `apps/louis`는 문서를, `apps/vision`은 공간과 놀이를 맡는다. `apps/vision`에는 문서 판독기를 넣을 수 없다. 문서와 화면이 함께 필요한 마디는 `apps/louis`나 `logis-center`에서 잇는다.

하지 않는 것: 업무 자료를 저장하고 잇는 일(`logis-center`), 통계와 판정 규칙을 새로 만드는 일(`premium-discount`), 정답을 엿보고 움직이는 일, 그림이나 글을 바깥으로 보내는 일.

## 2. 갈래와 단계

실패는 앞 단계부터 본다. "앱이 닿는 길"은 2026-12-25에 소스를 읽어 확인했다.

### 글과 그림을 벡터로 — `louis-vision.encode`

받는 것은 글이나 그림, 내는 것은 768차원 벡터다. 같은 글은 어느 앱이, 어느 정밀도로, 몇 개를 묶어 물어도 같은 자리에 와야 한다.

| 단계 | 코드 | 앱이 닿는 길 |
|---|---|---|
| 모델 열기 | `crates/lv-core/src/gemma_embed.rs::load_with_config_on` | 세 앱이 모두 켤 때 |
| 정밀도 바꾸기 | `crates/lv-core/src/quant.rs::cache_key` | 위와 같다. 만든 방법이 다르면 다른 이름으로 보관한다 |
| 글을 벡터로 | `crates/lv-core/src/gemma_embed.rs::embed_batch_parts` | 세 앱의 저장과 찾기 |
| 그림을 벡터로 | `crates/lv-core/src/gemma_embed.rs::embed_dense_grid` | `logis-center`의 그림 쪽 읽기(`extract_from_image`)만. 이 저장소의 앱은 아직 부르지 않는다 |

### 문서를 값으로 — `louis-vision.documents`

받는 것은 문서 파일의 바이트와 이름, 내는 것은 구조(`DocIr`: 제목, 문단, 표)와 필드마다의 값이다.

| 단계 | 코드 | 앱이 닿는 길 |
|---|---|---|
| 형식 풀기 | `crates/lv-doc/src/docs/mod.rs::parse_docs_bytes` | `docs_open`. `logis-center`의 `document_html`도 이것을 부른다. 숨은 HTML 글은 여기서(`html_native.rs`) 빠진다. PDF의 글과 표는 몇 쪽의 것인지 지켜 `DocIr::pages`가 쪽마다 나눠 준다. `logis-center`의 무역 서류 길이 이것으로 읽는다 |
| 정리와 가림 | `crates/lv-doc/src/docs/sanitize.rs::sanitize_doc_ir` | 위와 같다. 숨은 글자, 닮은 글자, 위험한 주소, 지갑 문구를 없앤다. 주민번호는 앱이 화면에 내보내기 직전에 가린다 |
| 서식 알기 | `crates/lv-domain/src/formats.rs::classify_domain_2depth` | `docs_open` |
| 라벨을 필드로 | `crates/lv-domain/src/formats.rs::extract_domain_facts` | `docs_open`. 사전에 없는 라벨은 이어서 `labels.rs`가 뜻으로 읽고 `premium-discount`의 배정에 맡긴다 |
| 값의 근거 | `crates/lv-doc/src/vision/grounding.rs::verify_claims_v2` | **없다.** `logis-center`는 이름이 같은 제 함수를 따로 쓴다 |
| 질의로 찾기 | `apps/louis/src/nl_query.rs::relation_rank` | `docs_search` |

### 이름으로 자리 찾기 — `louis-vision.find`

받는 것은 그림과 이름, 내는 것은 자리(점)와 점수다.

| 단계 | 코드 | 앱이 닿는 길 |
|---|---|---|
| 이름의 뜻 | `apps/vision/crates/sandbox-runtime/src/vision_compat/locate.rs::warm_labels` | 로봇 모의실험의 기록 시험(`test_start`) 안에서만. 이름의 첫 말 하나만 벡터로 바꾼다 |
| 그림의 조각 | `crates/lv-core/src/gemma_vision.rs::preprocess_dense_sim` | 위와 같다. 어떤 그림이든 18 × 12 조각이다 |
| 견주기 | `crates/lv-spatial/src/locate.rs::label_heats_bank_neutral` | 위와 같다. `premium-discount`의 `matrix.rs`로 견준다 |
| 자리 정하기 | `apps/vision/crates/sandbox-runtime/src/vision_compat/locate.rs::points_with_presence` | 위와 같다 |

바깥 그림과 이름을 받아 자리를 돌려주는 명령은 아직 없다. 앱이 처음 켜질 때의 찾기는 렌더러의 정답을 읽는 대역이다.

### 본 것만으로 움직이기 — `louis-vision.act`

받는 것은 네 방향의 일인칭 그림과 제 자리, 내는 것은 행동이다.

| 단계 | 코드 | 앱이 닿는 길 · 앱이 남기는 말 |
|---|---|---|
| 칸 알아보기 | `apps/vision/crates/sandbox-game/src/learned_view.rs::columns` | `game_play` · `[PLAY LOOK] … blocks` |
| 몹 보기 | `apps/vision/crates/sandbox-game/src/observer.rs::follow` | `game_play` · `[PLAY LOOK] … mobs`. 이 수는 `follow`가 기억하기 **전에** 읽은 것이다 |
| 땅 높이 읽기 | `apps/vision/crates/sandbox-game/src/observer.rs::read_any` | `game_play` · `[PLAY LOOK] … ground` |
| 계획하고 움직이기 | `apps/vision/crates/sandbox-game/src/observer.rs::run_ladder_live_reader` | `game_play` · `[PLAY]` |

### 화면과 소리로 겨루기 — `louis-vision.battle`

받는 것은 1024x576 그림과 32kHz 스테레오 소리뿐이고, 내는 것은 1/30초 걸음마다의 키와 마우스다. AUBG가 공개한 형식과 같다. 섬과 규칙과 소리는 모두 우리 것이고, 다른 게임에 이어지지 않는다.

| 단계 | 코드 | 앱에서 |
|---|---|---|
| 화면의 글자와 지도 | `apps/vision/crates/sandbox-game/src/battleground/player.rs::read_signs`, `read_map` | `battle_play` |
| 사람과 물건 보기 | `…/battleground/island_eyes.rs::people_and_things` | EmbeddingGemma 2가 있을 때. 없으면 보지 않는다 |
| 걸어갈 쪽 보기 | `…/battleground/island_eyes.rs::said_and_ways` | 위와 같다 |
| 소리 듣기 | `…/battleground/ears.rs::hear_piece` | 위와 같다 |
| 길 찾아 가기 | `…/battleground/survivor.rs::plan`, `go` | `battle_play` |
| 싸우고 살아남기 | `…/battleground/survivor.rs::decide` | `battle_play` |

`told`로 감각을 하나씩 정답으로 바꾸면 어느 단계가 점수를 쥐고 있는지 보인다. 진단이지 점수가 아니다.

## 3. N:N 세계 (자식 시나리오)

부모가 넘긴 실패는 아래 세계의 **새 검사**가 된다. 정답은 사람이 적지 않고 세계가 계산한다.

| 세계 | 갈래 | 무엇이 얽히나 | 앱을 지나나 | 돌리는 법 (benchmark 저장소) |
|---|---|---|---|---|
| 문서의 세계: 회사 4곳의 업무 문서 200건, 질문 168개 | documents | 같은 번호로 엮인 서식 16가지, 여덟 형식, 네 언어의 글, 열두 언어의 질문. 그 200건에 없던 모양의 작은 파일 여섯(날짜 칸이 든 엑셀, 빈칸이 든 품목표, 세미콜론 CSV, 기호와 줄바꿈이 든 워드와 한글 문서) | 찾기는 앱의 함수(`docs_open`, `docs_search`의 바로 뒤). 읽기는 시험 프로그램이 같은 라이브러리를 부른다 | `scripts/count_documents.py`, `scripts/count_fields.py search` |
| 라벨을 바꾼 세계: 같은 문서 × 라벨 다섯 벌 | documents | 처음 보는 라벨, 뜻이 가까운 두 금액, 문서에 없는 필드 | 시험 프로그램이 앱의 라이브러리를 부른다 | `scripts/count_fields.py draw`, `count` |
| 놀이의 세계: 앱이 만드는 맵, 13단 사다리 | act | 지형, 몹, 밤, 제가 놓은 것, 기억 | 화면의 명령 둘(`world_new`, `game_play`)만 | `scripts/run_play_world.py` |
| 겨루기의 세계: 앱이 만드는 섬, 봇 99명과 한 판 | battle | 언덕, 강과 다리, 마을과 집 안, 숲, 줄어드는 안전구역, 벽 뒤와 언덕 너머의 소리 | 화면의 명령 둘(`world_new`, `battle_play`)만 | `scripts/run_battle_world.py` |
| **벡터의 세계: 없다** | encode | 만들 것: 열두 언어의 같은 글을 세 앱, 여러 정밀도, 하나씩과 묶어서로 벡터로 바꾸고, 서로와 원본(F32)에 견준다. 짧은 글과 긴 글을 섞어 묶는다 | – | 앱마다 벡터를 내보내는 길은 있다: 이 저장소는 `bench_embed_text`, `logis-center`는 `synthetic_eval::embed_dump`, `premium-discount`는 서버로 보내는 글 |
| **찾기의 세계: 없다** | find | 만들 것: 같은 글자가 여러 곳에 있는 화면, 열두 언어의 이름, 글자 없는 아이콘, 찾는 것이 없는 화면 | – | 가장 가까운 것은 `apps/vision/crates/sandbox-runtime/tests/ml_ab.rs`다. 이름, 닮은 방해물, 없는 장면을 알지만 옛 모델로만 돈다 |

문서의 세계는 `logis-center.fields`도 함께 쓴다. 같은 1,628쌍을 두 저장소가 각각 세므로 **배턴이 건너갈 때 잃는 것**이 드러난다.

**계약으로 적힌 N:N은 자식 시나리오로 세지 않는다.** LV-VNN 18가지, `docs_nn` 108칸, `vision_sim_nn` 12가지, `ui_nn` 36가지, 로봇의 `nn_scenarios` 22가지는 라이브러리나 흉내 낸 화면의 시험이다. 갈래의 단계를 지나지 않는다. 지키는 데는 계속 쓰고, 앱에 이어지는 날 위의 세계로 올린다.

`SyntheticData/diag`는 바이트까지 대조하는 자료다. 새 검사를 그 폴더에 넣지 말고 생성기(`SyntheticData/relational`)에 더한다. 개발에는 진단 씨앗 `20260501`만 쓰고 `--release-seal`은 열지 않는다.

## 4. 맡은 마디

| 부모의 마디 | 갈래 · 단계 | 세계에서 되살리는 곳 |
|---|---|---|
| `one-world.1` | documents · 형식 풀기 | 문서의 세계. 무역 서류의 모양(두 단, 도장, 이어지는 표)을 더한다 |
| `webmainbench.1` | documents · 형식 풀기 | 아직 없다. 숨은 글과 보이는 글이 섞인 웹 쪽을 만든다. 숨은 상자에 진짜 본문이 든 쪽도 넣는다 |
| `belebele.1` | documents · 형식 풀기 | 문서의 세계. 우리 글을 여덟 형식에 담는다 |
| `profanity-12.2` | documents · 정리와 가림 | 아직 없다. 숨은 글자와 닮은 글자로 꾸민 말을 담은 문서를 만든다. 원문은 저장소에 적지 않는다 |
| `minecraft-like.1` | act · 칸 알아보기 | 놀이의 세계 |
| `minecraft-like.2` | act · 몹 보기 | 놀이의 세계. 보지 않은 쪽에 있던 몹과 잘못 읽은 몹을 따로 센다 |
| `minecraft-like.3` | act · 땅 높이 읽기 | 놀이의 세계 |
| `minecraft-like.5` | act · 계획하고 움직이기 | 놀이의 세계. 처음 못 오른 단과 멈춘 까닭 |
| `aubg.1` | battle · 시작하기 | 겨루기의 세계. 비행기에서 집 곁에 내려 총을 구하는가 |
| `aubg.2` | battle · 화면의 글자와 지도 | 겨루기의 세계. 지도를 펴고 덮은 모든 화면 |
| `aubg.3` | battle · 사람과 물건 보기 | 겨루기의 세계. 못 본 것과 지어낸 것을 함께 센다 |
| `aubg.4` | battle · 걸어갈 쪽 보기 | 겨루기의 세계. 집 안과 숲에서 열린 쪽과 막힌 쪽 |
| `aubg.5` | battle · 소리 듣기 | 겨루기의 세계. 남의 총소리와 발소리의 쪽 |
| `aubg.6` | battle · 제때 답하기 | 겨루기의 세계. 결정 하나가 게임의 세 걸음(100ms) 안에 끝났는가. 기다리지 않는 판에서는 그동안 키가 풀린다 |
| `aubg.7` | battle · 길 찾아 가기 | 겨루기의 세계. 가려던 만큼 갔는가 |
| `aubg.8` | battle · 싸우고 살아남기 | 겨루기의 세계. 순위 점수와, 감각을 알려 준 판과의 차이 |
| `screenspot.1` | find · 이름의 뜻 | 찾기의 세계: 같은 것을 부르는 여러 말 |
| `screenspot.2` | find · 그림의 조각 | 찾기의 세계: 조각보다 작은 단추 |
| `screenspot.3` | find · 견주기 | 찾기의 세계: 같은 글자가 여러 곳에 있는 화면 |
| `screenspot.5` | find · 자리 정하기 | 찾기의 세계: 찾는 것이 없는 화면 |

## 5. 실패를 받는 법

부모는 마디의 이름으로 바로 넘긴다: `python scripts/loop.py hand one-world.1 --why "어떤 실패인가"`. 아래는 갈래에서 갈래로 넘기는 명령이다. 바로 이어진 갈래끼리만 된다.

| 받는 갈래 | 넘기는 명령 |
|---|---|
| encode | `python scripts/loop.py hand premium-discount.meaning --to louis-vision.encode --why "…"` (`logis-center`의 세 갈래와 이 저장소의 `documents`, `find`, `act` 어디서나) |
| documents | `python scripts/loop.py hand logis-center.fields --to louis-vision.documents --why "one-world.1: …"` |
| find | `python scripts/loop.py hand louis-vision.act --to louis-vision.find --why "screenspot.3: …"` |
| act | `python scripts/loop.py hand louis-vision.find --to louis-vision.act --why "minecraft-like.2: …"` |

1. 넘어온 말에 벤치마크의 과제가 들어 있으면 받지 않는다. 종류로 다시 적어 달라고 한다.
2. 그 종류를 세계에 넣는다. 다른 회사, 다른 언어, 다른 형식으로도 되살아나야 한다.
3. 되살아나면 `python scripts/loop.py take louis-vision.<갈래> --check "<기록에 남는 새 검사의 말>"`. 예전 기록에 이미 있던 말을 대지 않는다.
4. **원인이 견주기나 배정의 계산이면 아래로 넘긴다:** `python scripts/loop.py hand louis-vision.documents --to premium-discount.relative --about one-world.1 --why "…"`. 같은 계산을 여기서 새로 짜지 않는다. `--about`은 무엇 때문인지를 잇는다. 실패는 지나온 자리로 되돌아가지 못한다.
5. 되살아나지 않으면 돌려보낸다. 까닭을 적는다: 이미 맞는 단계인가, 배턴을 받은 쪽이 떨어뜨렸는가.

<a id="up"></a>
## 6. 고친 것을 올리는 법

1. `premium-discount`의 고침이 먼저 들어왔는지 본다. 고정을 올렸으면 `.github/scripts/verify-pins.py`의 기대값도 함께 올린다.
2. 합친 뒤 `logis-center`와 `premium-discount`의 앱 · 눈 평가기가 이 저장소의 새 버전으로 고정을 올린다. 둘이 같은 버전을 가리켜야 한다. 뒤처진 쪽은 `python scripts/loop.py ring`이 알려 준다.
3. `python .github/scripts/verify-pins.py --tier all`이 통과해야 한다. 버전은 이 문서에 적지 않는다. `Cargo.toml`이 답이다.
4. 바퀴를 닫으면 위 갈래와 부탁한 이어달리기에 "다시 재기"가 붙는다([올리는 쪽지](https://github.com/Qntology/benchmark/blob/main/HARNESS.md#notes)). `lv-core`를 고쳤으면 `encode`의 바퀴로 닫는다. 그 위에 선 일곱 갈래가 모두 다시 잰다.
5. `logis-center`가 사본을 들고 있는 것(값의 근거 확인, 읽을 수 있는 자리의 지도, 배치 캐시)은 여기를 고쳐도 위로 가지 않는다. 사본을 이 저장소의 것으로 바꾸는 일을 위 갈래에 넘긴다.

나아지지 않았으면 되돌린다. 부모가 나빠졌다고 하면 이 저장소만 앞 버전으로 되돌린다.

## 7. 지킬 것

- `crates/lv-*`에는 네트워크, 저장소, 창 라이브러리와 평가의 이름이 들어오지 않는다. CI가 막는다(`verify-pins.py`, `deny.toml`).
- 놀이꾼과 찾기는 정답을 읽지 않는다. 알려 주는 판(`told`)은 진단에만 쓴다.
- 읽을 수 없으면 읽지 않는다. 점수를 위해 거절하는 문턱을 낮추지 않는다.
- 주민번호 같은 것은 정해진 가림 글자로만 내보낸다.
- 벤치마크의 그림과 그것으로 배운 가중치를 저장소에 넣지 않는다. 가중치와 실행 기록은 커밋하지 않는다.
- 시험이 통과해도 앱이 닿지 않으면 고친 것이 아니다.

## 8. 지금 고칠 것 (2026-12-25)

| 곳 | 무엇이 문제인가 |
|---|---|
| encode 전체 | 세계가 없다. 세 프로젝트가 함께 서 있는 바닥인데 한 번도 재지 않았다. 2026-12-24에 두 앱이 다르게 양자화한 모델에 같은 이름을 붙인 일도 우연히 찾았다 |
| find · 견주기 | 2026-12-27에 앱의 눈(`Gemma2Locator`)을 바깥 그림으로 처음 쟀다(`examples/locate_screens.rs`). 문장을 하나씩 물으면 화면에서 1,272개 중 30개(2.4%)로 운(2.1%)과 가를 수 없다. **조밀 패치 헤드가 이름을 거의 내지 못한다:** 같은 화면 200문항을 비슷한 그림 크기와 같은 보정으로 물으면 헤드 15개, 인코더의 조각 46개다(운이면 4개). 단색 도형 넷만 있는 그림에서는 인코더가 240 / 240, 헤드가 많아야 71 / 240이고 맞힌 것은 거의 초록과 빨강뿐이다. 앱이 그림을 288×192로 눌러 줄이는 것도 잃는 몫이다. 바깥 그림을 받는 명령, 찾기의 세계, "없다"고 말하는 문턱도 아직 없다 |
| act · 몹 보기 | 이 갈래에서 가장 약한 단계다. 가까운 몹을 890번 중 620번만 바로 본다 |
| act의 정직함 | `truth_reads`가 0이라는 것은 증거가 되지 못한다. 그 수를 올리는 제품 코드가 없어 늘 0이다. 정답과 본 것을 타입으로 가른 시험(`observation_oracle_split.rs`)이 진짜 울타리다. 세는 자리를 제어 길에 넣거나 증거를 바꾼다 |
| documents · 정리와 가림 | 남아야 할 줄과 지워야 할 줄 21개와 숨은 시트 하나를 센다(`scripts/count_documents.py --cleaned`). 숨은 글자, 흰 글자, 닮은 글자는 시험으로만 막는다. 그것까지 담은 세계가 있어야 한다 |
| documents · 값의 근거 | 어느 앱도 쓰지 않는다. `logis-center`의 사본과 하나로 합친다 |
| 스캔한 문서 | 글이 없는 쪽을 `page_fallbacks`가 이제 쪽마다 짚지만, 그 쪽을 그림으로 읽게 보내는 앱이 아직 없다. 글이 하나도 없는 PDF는 빈 문서로 넘긴다 |
| 길 찾기 | 하네스의 자동 길 찾기는 이름으로 찾아 값의 근거와 find의 길을 틀리게 낸다. 2장의 표가 맞다 |
