//! 화면 종류: 화면 감시기가 읽은 화면을 어떻게 다루는지. raon-zena 의 단어 사전(`zena_lexicon`)과 비전 앵커 은행이
//! 같은 값을 쓴다. 값 자체는 모델과 무관해 premium-discount-sds 의 `geometry` 에 있다 (비전 crate 없이 호스트가 쓸 수 있게).

pub use lv_sds::geometry::VisionKind;
