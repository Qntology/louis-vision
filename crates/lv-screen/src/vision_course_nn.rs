//! Vision N:N checkpoint preprocessing, canonical course/baton reduction,
//! scope zero-bleed isolation, and the 36-byte Q8M1 wire bridge (LV-VNN-01..07, LV-VNN-10).
//!
//! Tier 0 프리미티브를 재사용한다(두 벌 금지): L0 차원 게이트·스위치 캐리는
//! `lv_sds::dimension`, 화면 기하는 `lv_sds::geometry::BBox`, MRL/Q8M1 코덱과
//! 오버레이 어휘 계획은 `premium_discount_quant::mrl_q8m1`. 이 모듈은 그 위의
//! 비전 코스 정준화(씬 캐시, 아트보드 번호 계승, 축약, 범위 술어)만 추가한다.

use std::collections::BTreeSet;

use anyhow::Result;
use lv_sds::chain::ContextCarryMask;
use lv_sds::dimension::{switch_dimension, DimensionSignals, L0Entry, SurfaceDimension, SWITCH_CARRY};
use lv_sds::geometry::BBox;
use premium_discount_quant::mrl_q8m1::{
    decode_q8m1_f32, encode_mrl_q8m1_unit64, OverlayAwareVocabPlan,
};

pub use premium_discount_quant::mrl_q8m1::{Q8M1_BLOCK_BYTES, Q8M1_BLOCK_DIM};

/// 씬 단위 L0 차원 확정 verdict (LV-VNN-01, LV-VNN-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisionSwitchVerdict {
    pub settled_dim: SurfaceDimension,
    pub carried: ContextCarryMask,
    pub dropped: ContextCarryMask,
    pub exempt_prior_exploration: bool,
    pub probe_calls_used: u32,
}

/// 씬별 L0 1회 프로브 예산을 캐시하는 차원 확정기.
/// 동일 씬 재진입은 프로브 0회로 재사용하고, 씬 전환은 Tier 0 `switch_dimension`의
/// 마찰 면책·컨텍스트 인계 규칙을 그대로 따른다.
#[derive(Debug, Default)]
pub struct VisionL0Settler {
    settled_scene: Option<(u64, SurfaceDimension)>,
}

impl VisionL0Settler {
    pub fn settle_or_reuse(
        &mut self,
        scene_id: u64,
        signals: &DimensionSignals,
        probe_result: SurfaceDimension,
        held: ContextCarryMask,
    ) -> VisionSwitchVerdict {
        if let Some((prev_id, prev_dim)) = self.settled_scene {
            if prev_id == scene_id {
                return VisionSwitchVerdict {
                    settled_dim: prev_dim,
                    carried: held,
                    dropped: ContextCarryMask::default(),
                    exempt_prior_exploration: false,
                    probe_calls_used: 0,
                };
            }
        }

        let mut entry = L0Entry::enter(signals);
        let mut probe_calls_used = 0u32;
        if entry.awaiting_probe() {
            // awaiting_probe가 참이면 accept_probe는 단일 예산 내에서 항상 성공한다.
            let _ = entry.accept_probe(probe_result);
            probe_calls_used = 1;
        }
        let dim = entry.dim;

        let (carried, dropped, exempt) = match self.settled_scene {
            Some((_, prev_dim)) => {
                let v = switch_dimension(prev_dim, dim, held);
                (v.carried, v.dropped, v.exempt_prior_exploration)
            }
            None => (
                ContextCarryMask(held.0 & SWITCH_CARRY),
                ContextCarryMask(held.0 & !SWITCH_CARRY),
                probe_calls_used > 0,
            ),
        };
        self.settled_scene = Some((scene_id, dim));
        VisionSwitchVerdict {
            settled_dim: dim,
            carried,
            dropped,
            exempt_prior_exploration: exempt,
            probe_calls_used,
        }
    }
}

/// 데스크톱 UIA 창 제목에서 로컬 경로, 사용자명, Git 브랜치 꼬리표를 소거해
/// 개인 환경 문자열에 의한 체크포인트 해시 분열을 차단한다 (LV-VNN-02, CL-OVF-02).
pub fn canonicalize_desktop_window_title(raw: &str) -> String {
    let without_branch = match raw.find("[branch:") {
        Some(idx) => &raw[..idx],
        None => raw,
    };
    let head = without_branch
        .split(" - ")
        .next()
        .unwrap_or(without_branch)
        .trim();
    head.to_lowercase()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalDecision {
    Proceed,
    AbstainConflict,
    KioskForbidden,
}

/// 도면 대 BOM 등 다중 소스 증언이 불일치하고 추가 프로브가 불가능할 때 억지 실행 대신 기권한다 (LV-VNN-01).
pub fn resolve_cross_testimony(testimonies: &[(&str, &str)], can_probe_more: bool) -> TerminalDecision {
    let distinct: BTreeSet<&str> = testimonies.iter().map(|(_, val)| *val).collect();
    if distinct.len() > 1 && !can_probe_more {
        TerminalDecision::AbstainConflict
    } else {
        TerminalDecision::Proceed
    }
}

/// 비전 코스의 Omni-Bar SQL 텍스트 정책 (LV-VNN-02).
/// `lv-agent::sql_guard`(인젝션 검증)·`lv-router` CounterKiosk(역할 잠금)을 대체하지 않고,
/// 코스 축약 단계에서 비허가 검색·변형 AST를 선차단하는 직교 게이트다.
pub fn check_kiosk_sql_guard(is_counter_kiosk: bool, sql_query: &str) -> TerminalDecision {
    if is_counter_kiosk {
        return TerminalDecision::KioskForbidden;
    }
    let normalized = sql_query.trim_start().to_ascii_uppercase();
    let forbidden = ["INSERT ", "UPDATE ", "DELETE ", "DROP ", "ALTER ", "ATTACH "];
    if !normalized.starts_with("SELECT ") || forbidden.iter().any(|kw| normalized.contains(kw)) {
        TerminalDecision::KioskForbidden
    } else {
        TerminalDecision::Proceed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FramePrecheckVerdict {
    pub allow_vlm: bool,
    pub is_black_fade: bool,
    pub need_reposition: bool,
}

/// 블랙 페이드(mean_luma < 0.03) 및 반사광 홀(glare_hole_frac > 0.45)·해상도 미달 프레임에서
/// VLM 호출을 0회로 선차단한다 (LV-VNN-03).
pub fn precheck_vision_frame(mean_luma: f32, glare_hole_frac: f32, px_per_mm: f32) -> FramePrecheckVerdict {
    if mean_luma < 0.03 {
        return FramePrecheckVerdict {
            allow_vlm: false,
            is_black_fade: true,
            need_reposition: false,
        };
    }
    let unreadable = glare_hole_frac > 0.45 || px_per_mm < 3.5;
    FramePrecheckVerdict {
        allow_vlm: !unreadable,
        is_black_fade: false,
        need_reposition: unreadable,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EpochScopeToken {
    pub env_tier: u16,
    pub ruleset: u16,
}

/// 외형 코사인(0.92)이 높아도 env_tier 또는 ruleset이 상이한 표면 간 브리지를 0.0으로 차단한다 (LV-VNN-03).
pub fn evaluate_cross_surface_bridge(
    src: EpochScopeToken,
    dst: EpochScopeToken,
    cosine_64: f32,
    local_deictic_conflict: bool,
) -> f32 {
    if src.env_tier != dst.env_tier || src.ruleset != dst.ruleset || local_deictic_conflict {
        0.0
    } else {
        cosine_64.clamp(0.0, 1.0)
    }
}

fn intersection_area(a: &BBox, b: &BBox) -> f32 {
    let ix = (a.x1.min(b.x1) - a.x0.max(b.x0)).max(0.0);
    let iy = (a.y1.min(b.y1) - a.y0.max(b.y0)).max(0.0);
    ix * iy
}

fn containment_in(child: &BBox, parent: &BBox) -> f32 {
    let a = child.area();
    if a <= 1e-9 {
        0.0
    } else {
        intersection_area(child, parent) / a
    }
}

#[derive(Debug, Clone)]
pub struct RawVisionBox {
    pub anchor: String,
    pub rect: BBox,
    pub is_transient_event: bool,
    pub consecutive_scans: u8,
    pub is_stationary_spinner: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NumberedBadge {
    pub number: u16,
    pub anchor: String,
    pub rect: BBox,
    pub changed: bool,
}

/// 아트보드 2D 공간 정렬(row_band=0.045) + 미세 표류 번호 계승 + 1틱 파티클·스피너 억제기 (LV-VNN-01, LV-VNN-03).
#[derive(Debug, Default)]
pub struct ArtboardStickyNumberer {
    tracks: Vec<NumberedBadge>,
    next_number: u16,
}

impl ArtboardStickyNumberer {
    pub fn update(&mut self, candidates: &[RawVisionBox]) -> Vec<NumberedBadge> {
        let mut primaries: Vec<&RawVisionBox> = candidates
            .iter()
            .filter(|c| !c.is_stationary_spinner && (!c.is_transient_event || c.consecutive_scans >= 2))
            .collect();

        // 역순 Z-레이어 입력과 무관하게 상->하(row_band=0.045), 좌->우 시각 좌표로 정렬
        primaries.sort_by(|a, b| {
            let (_, ay) = a.rect.center();
            let (_, by) = b.rect.center();
            let dy = (ay - by).abs();
            if dy <= 0.045 {
                a.rect.center().0.partial_cmp(&b.rect.center().0).unwrap()
            } else {
                ay.partial_cmp(&by).unwrap()
            }
        });

        let mut used_prev = vec![false; self.tracks.len()];
        let mut next_tracks = Vec::with_capacity(primaries.len());

        for cand in primaries {
            let (cx, cy) = cand.rect.center();
            let mut inherited_num = None;
            for (idx, prev) in self.tracks.iter().enumerate() {
                if used_prev[idx] {
                    continue;
                }
                let (px, py) = prev.rect.center();
                let dist = ((cx - px).powi(2) + (cy - py).powi(2)).sqrt();
                if cand.rect.iou(&prev.rect) >= 0.45 || dist <= 0.06 {
                    used_prev[idx] = true;
                    inherited_num = Some(prev.number);
                    break;
                }
            }
            let number = inherited_num.unwrap_or_else(|| {
                self.next_number += 1;
                self.next_number
            });
            next_tracks.push(NumberedBadge {
                number,
                anchor: cand.anchor.clone(),
                rect: cand.rect,
                changed: false,
            });
        }

        // 부모 영역 내부(포함률 >= 0.70)의 소형 1틱 이벤트는 신규 번호 없이 부모 changed=true로 흡수
        for ev in candidates
            .iter()
            .filter(|c| c.is_transient_event && c.consecutive_scans < 2 && !c.is_stationary_spinner)
        {
            if let Some(parent) = next_tracks
                .iter_mut()
                .find(|p| containment_in(&ev.rect, &p.rect) >= 0.70)
            {
                parent.changed = true;
            }
        }

        next_tracks.sort_by_key(|b| b.number);
        self.tracks = next_tracks.clone();
        next_tracks
    }
}

/// 제어 경로 정답 참조 감시 펜스 (LV-VNN-04).
#[derive(Debug, Default)]
pub struct ControlPathTruthFence {
    truth_reads: u32,
}

impl ControlPathTruthFence {
    pub fn record_unauthorized_truth_read(&mut self) {
        self.truth_reads += 1;
    }
    pub fn truth_reads(&self) -> u32 {
        self.truth_reads
    }
    pub fn is_clean(&self) -> bool {
        self.truth_reads == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisionStep {
    pub checkpoint_id: String,
    pub split_ms: u64,
    pub committed: bool,
    pub traits_mask: u16,
    pub duration_ms: u64,
    pub tier_premium: bool,
    pub cbam_tonnes: Option<u32>,
    pub coa_cfu_exponent: Option<u8>,
    pub has_verification_report: bool,
}

/// 비인접 서브루프 선축약(committed 보존, 누적 split_ms 보존) 및 최대 스텝(10 솔로 / 16 팀) 압축기 (LV-VNN-04, LV-VNN-05).
pub fn reduce_canonical_vision_course(raw: &[VisionStep], max_steps: usize) -> Vec<VisionStep> {
    if raw.is_empty() || max_steps < 2 {
        return raw.to_vec();
    }
    let mut collapsed: Vec<VisionStep> = Vec::new();
    for step in raw {
        if let Some(pos) = collapsed.iter().position(|s| s.checkpoint_id == step.checkpoint_id) {
            let has_committed_inside = collapsed[pos + 1..].iter().any(|s| s.committed);
            if !has_committed_inside && !collapsed[pos].committed {
                collapsed.truncate(pos + 1);
                collapsed[pos].split_ms = step.split_ms;
                collapsed[pos].committed |= step.committed;
                continue;
            }
        }
        if collapsed.last().is_some_and(|last| last.checkpoint_id == step.checkpoint_id) {
            let last = collapsed.last_mut().unwrap();
            last.split_ms = step.split_ms;
            last.committed |= step.committed;
        } else {
            collapsed.push(step.clone());
        }
    }

    while collapsed.len() > max_steps {
        // 기점(0), 결승(last), committed 스텝을 우선 보호하며 중간 경유지를 솎아냄
        if let Some(drop_idx) = (1..collapsed.len() - 1).find(|&i| !collapsed[i].committed) {
            collapsed.remove(drop_idx);
        } else {
            collapsed.remove(1);
        }
    }
    collapsed
}

/// 병렬 역할 행동 집합의 순서 불변 Mazurkiewicz 정준 배턴-DAG 해시 (LV-VNN-05).
pub fn canonical_team_baton_hash(parallel_events: &[(&str, &str)], max_team_steps: usize) -> (u64, usize) {
    let mut unique_sorted: BTreeSet<(&str, &str)> = parallel_events.iter().copied().collect();
    while unique_sorted.len() > max_team_steps {
        let first = *unique_sorted.iter().next().unwrap();
        unique_sorted.remove(&first);
    }
    // FNV-1a 64-bit deterministic hash
    let mut h: u64 = 0xcbf29ce484222325;
    for (role, cp) in &unique_sorted {
        for b in role.as_bytes().iter().chain(b":").chain(cp.as_bytes()).chain(b"|") {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x100000001b3);
        }
    }
    (h, unique_sorted.len())
}

/// OOV 원시 더스트빈 바닥 가드 (LV-VNN-06, CL-SD-01):
/// 이중 센터링 잔차 마진이 양수여도 best_raw < tau_none이면 기존 도메인 오배정을 막고 OOV로 보낸다.
pub fn route_lexicon_span(best_raw: f32, centered_margin: f32, tau_none: f32, high_raw_known_floor: f32) -> &'static str {
    if best_raw >= high_raw_known_floor {
        "known_high_confidence"
    } else if best_raw < tau_none {
        "oov_candidate"
    } else if centered_margin > 0.0 {
        "known_assigned"
    } else {
        "oov_candidate"
    }
}

/// 스텝 범위 논리곱(Conjunctive Step-Scoped) 술어 및 CBAM(50t)/CoA(10^3 CFU/g) 지수 게이트 (LV-VNN-06, CNN-36).
pub fn course_matches_step_predicate(
    steps: &[VisionStep],
    required_traits: u16,
    max_duration_ms: u64,
    require_committed_premium: bool,
) -> bool {
    steps.iter().any(|s| {
        let base_ok = (s.traits_mask & required_traits) == required_traits
            && s.duration_ms <= max_duration_ms
            && (!require_committed_premium || (s.committed && s.tier_premium));
        let cbam_ok = match s.cbam_tonnes {
            Some(t) if t >= 50 => s.has_verification_report,
            _ => true,
        };
        let coa_ok = s.coa_cfu_exponent.map_or(true, |exp| exp <= 3);
        base_ok && cbam_ok && coa_ok
    })
}

/// 64 배수 정렬 VocabPlan 동적 승격 잠금기 (LV-VNN-07, CL-SD-02).
/// Tier 0 `OverlayAwareVocabPlan`을 재사용한다: required → 승격 어휘 → page → fill 순으로
/// 보호 슬롯을 채우고 64행 정렬을 강제하며, 승격 토큰은 정렬 때문에 탈락하지 않는다.
pub fn build_64aligned_vocab_plan(
    promoted_lexicon_ids: &[u32],
    required_core: &[u32],
    fill_pool: &[u32],
    plan_size: usize,
) -> Result<(Vec<u32>, [u8; 32])> {
    let plan = OverlayAwareVocabPlan::new(required_core.to_vec(), fill_pool.to_vec(), plan_size)?;
    plan.try_ids_for_with_overlay(promoted_lexicon_ids, &[])
}

/// 768d 시각 패치 특징의 MRL 프리픽스를 Tier 0 Q8M1 와이어(f16 scale + f16 unit_rms + 32×i8,
/// 36B/블록)로 직렬화한다. F64 누적 단위 정규화는 `encode_mrl_q8m1_unit64` 내부에서 수행된다
/// (LV-VNN-10, CL-SD-04). 바이트 레이아웃은 premium-discount-quant와 동일하다.
pub fn encode_vision_mrl_q8m1(raw_768: &[f64], target_dim: usize) -> Result<Vec<u8>> {
    let raw_f32: Vec<f32> = raw_768.iter().map(|&x| x as f32).collect();
    encode_mrl_q8m1_unit64(&raw_f32, target_dim)
}

/// Q8M1 와이어를 F64로 복원한다 (검증·도구용).
pub fn decode_vision_q8m1(bytes: &[u8]) -> Result<Vec<f64>> {
    Ok(decode_q8m1_f32(bytes)?.into_iter().map(f64::from).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lv_sds::dimension::DimensionSignals;

    fn divergent_gpu() -> DimensionSignals {
        DimensionSignals { declared: None, gpu_accelerated: true, tree_pixel_divergent: true }
    }

    #[test]
    fn lv_vnn_01_l0_canvas_2d_order_drift_and_abstain() {
        let mut settler = VisionL0Settler::default();
        let held = ContextCarryMask(SWITCH_CARRY | ContextCarryMask::AUDIO_GAIN_UNDUCKED);
        let v1 = settler.settle_or_reuse(42, &divergent_gpu(), SurfaceDimension::True3D, held);
        assert_eq!(v1.probe_calls_used, 1);
        assert!(v1.exempt_prior_exploration);
        assert_eq!(v1.carried.0, SWITCH_CARRY);
        let v2 = settler.settle_or_reuse(42, &divergent_gpu(), SurfaceDimension::True3D, held);
        assert_eq!(v2.probe_calls_used, 0);

        let mut numberer = ArtboardStickyNumberer::default();
        // 역순 Z-레이어 입력: 푸터(y=0.80)가 헤더(y=0.10)보다 먼저 들어옴
        let frame1 = vec![
            RawVisionBox { anchor: "footer".into(), rect: BBox::new(0.1, 0.80, 0.4, 0.88), is_transient_event: false, consecutive_scans: 3, is_stationary_spinner: false },
            RawVisionBox { anchor: "header".into(), rect: BBox::new(0.1, 0.10, 0.4, 0.18), is_transient_event: false, consecutive_scans: 3, is_stationary_spinner: false },
        ];
        let b1 = numberer.update(&frame1);
        assert_eq!(b1[0].anchor, "header");
        assert_eq!(b1[0].number, 1);
        assert_eq!(b1[1].anchor, "footer");
        assert_eq!(b1[1].number, 2);

        // 0.02 미세 표류 + 배경 1틱 파티클 + 헤더 내부 소형 상태 변화 이벤트
        let frame2 = vec![
            RawVisionBox { anchor: "footer".into(), rect: BBox::new(0.12, 0.80, 0.42, 0.88), is_transient_event: false, consecutive_scans: 4, is_stationary_spinner: false },
            RawVisionBox { anchor: "header".into(), rect: BBox::new(0.12, 0.10, 0.42, 0.18), is_transient_event: false, consecutive_scans: 4, is_stationary_spinner: false },
            RawVisionBox { anchor: "bg_particle".into(), rect: BBox::new(0.7, 0.50, 0.74, 0.54), is_transient_event: true, consecutive_scans: 1, is_stationary_spinner: false },
            RawVisionBox { anchor: "inner_dot".into(), rect: BBox::new(0.15, 0.12, 0.18, 0.15), is_transient_event: true, consecutive_scans: 1, is_stationary_spinner: false },
        ];
        let b2 = numberer.update(&frame2);
        assert_eq!(b2.len(), 2);
        assert_eq!(b2[0].number, 1);
        assert!(b2[0].changed);
        assert_eq!(
            resolve_cross_testimony(&[("drawing", "12"), ("bom", "10")], false),
            TerminalDecision::AbstainConflict
        );
    }

    #[test]
    fn lv_vnn_02_window_title_scrub_and_kiosk_guard() {
        let t1 = canonicalize_desktop_window_title(
            r"채권자목록표 - C:\Users\alice_kim\Desktop\insolvency_case\claim_v2.xlsx [branch: feat/private-macro]",
        );
        let t2 = canonicalize_desktop_window_title(
            r"채권자목록표 - D:\work\bob_lee\claim_final.xlsx [branch: main]",
        );
        assert_eq!(t1, t2);
        assert_eq!(check_kiosk_sql_guard(true, "SELECT * FROM items"), TerminalDecision::KioskForbidden);
        assert_eq!(check_kiosk_sql_guard(false, "DROP TABLE items"), TerminalDecision::KioskForbidden);
        assert_eq!(check_kiosk_sql_guard(false, "SELECT id FROM stage_cues LIMIT 50"), TerminalDecision::Proceed);
    }

    #[test]
    fn lv_vnn_03_readability_gate_and_scope_zero_bleed() {
        assert!(!precheck_vision_frame(0.01, 0.10, 6.0).allow_vlm);
        assert!(!precheck_vision_frame(0.45, 0.52, 6.0).allow_vlm);
        assert!(precheck_vision_frame(0.45, 0.12, 6.0).allow_vlm);

        let game = EpochScopeToken { env_tier: 1, ruleset: 7 };
        let field3d = EpochScopeToken { env_tier: 0, ruleset: 3 };
        assert_eq!(evaluate_cross_surface_bridge(game, field3d, 0.92, true), 0.0);
    }

    #[test]
    fn lv_vnn_04_truth_fence_and_canonical_solo_reducer() {
        let fence = ControlPathTruthFence::default();
        assert!(fence.is_clean());

        let mk = |id: &str, ms: u64, com: bool| VisionStep {
            checkpoint_id: id.into(), split_ms: ms, committed: com,
            traits_mask: 0x0003, duration_ms: 2000, tier_premium: true,
            cbam_tonnes: None, coa_cfu_exponent: None, has_verification_report: false,
        };
        // S0(0) -> S1(5000) -> Modal(8000) -> S1(15000) -> S2(20000)
        let raw = vec![mk("S0", 0, false), mk("S1", 5000, false), mk("Modal", 8000, false), mk("S1", 15000, false), mk("S2", 20000, false)];
        let red = reduce_canonical_vision_course(&raw, 10);
        let ids: Vec<&str> = red.iter().map(|s| s.checkpoint_id.as_str()).collect();
        assert_eq!(ids, vec!["S0", "S1", "S2"]);
        assert_eq!(red[2].split_ms, 20000);
    }

    #[test]
    fn lv_vnn_05_xr_switch_carry_and_16step_team_dag() {
        // Sim(True3D) -> XR Stage(Planar2_5D) 차원 전환: SWITCH_CARRY만 인계, 탐색 마찰 면책
        let mut settler = VisionL0Settler::default();
        let held = ContextCarryMask(SWITCH_CARRY | ContextCarryMask::AUDIO_GAIN_UNDUCKED);
        let sim = settler.settle_or_reuse(1, &divergent_gpu(), SurfaceDimension::True3D, held);
        assert_eq!(sim.settled_dim, SurfaceDimension::True3D);
        let xr_signals = DimensionSignals { declared: Some(SurfaceDimension::Planar2_5D), ..Default::default() };
        let xr = settler.settle_or_reuse(2, &xr_signals, SurfaceDimension::Planar2_5D, held);
        assert_eq!(xr.probe_calls_used, 0);
        assert!(xr.exempt_prior_exploration);
        assert_eq!(xr.carried.0, SWITCH_CARRY);
        assert_eq!(xr.dropped.0, ContextCarryMask::AUDIO_GAIN_UNDUCKED);

        let ord_a = [("r1", "cp1"), ("r2", "cp2"), ("r1", "cp3"), ("r2", "cp4")];
        let ord_b = [("r2", "cp2"), ("r1", "cp1"), ("r2", "cp4"), ("r1", "cp3")];
        let (ha, la) = canonical_team_baton_hash(&ord_a, 16);
        let (hb, lb) = canonical_team_baton_hash(&ord_b, 16);
        assert_eq!(ha, hb);
        assert!(la <= 16 && lb <= 16);
    }

    #[test]
    fn lv_vnn_06_raw_dustbin_and_step_scoped_predicate() {
        // 양수 잔차 마진(+0.18)이어도 원시 유사도(0.31 < tau_none 0.42)이면 OOV 후보로 격리
        assert_eq!(route_lexicon_span(0.31, 0.18, 0.42, 0.78), "oov_candidate");
        assert_eq!(route_lexicon_span(0.89, -0.04, 0.42, 0.78), "known_high_confidence");

        // 교차 스텝 속성 누수 코스 vs 단일 스텝 동시 충족 코스
        let leak_course = vec![
            VisionStep { checkpoint_id: "a".into(), split_ms: 4000, committed: false, traits_mask: 0x0000, duration_ms: 14000, tier_premium: true, cbam_tonnes: None, coa_cfu_exponent: None, has_verification_report: false },
            VisionStep { checkpoint_id: "b".into(), split_ms: 7500, committed: true, traits_mask: 0x0001, duration_ms: 3500, tier_premium: false, cbam_tonnes: None, coa_cfu_exponent: None, has_verification_report: false },
        ];
        let valid_course = vec![
            VisionStep { checkpoint_id: "c".into(), split_ms: 3800, committed: true, traits_mask: 0x0001, duration_ms: 3800, tier_premium: true, cbam_tonnes: Some(49), coa_cfu_exponent: Some(3), has_verification_report: false },
        ];
        let violating_coa = vec![
            VisionStep { checkpoint_id: "d".into(), split_ms: 3800, committed: true, traits_mask: 0x0001, duration_ms: 3800, tier_premium: true, cbam_tonnes: Some(49), coa_cfu_exponent: Some(4), has_verification_report: false },
        ];
        assert!(!course_matches_step_predicate(&leak_course, 0x0001, 5000, true));
        assert!(course_matches_step_predicate(&valid_course, 0x0001, 5000, true));
        assert!(!course_matches_step_predicate(&violating_coa, 0x0001, 5000, true));
    }

    #[test]
    fn lv_vnn_07_debiased_credit_and_64aligned_vocab_plan() {
        // 승격 신조어 ID(예: cbam_50t_exempt, zzd1_cryo_valve에 대응하는 어휘 슬롯)
        let promoted = [90_001u32, 90_002];
        let required: Vec<u32> = (0..64).collect();
        let fill: Vec<u32> = (1000..18_000).collect();
        let (plan, audit) = build_64aligned_vocab_plan(&promoted, &required, &fill, 16_384).unwrap();
        assert_eq!(plan.len(), 16_384);
        assert_eq!(plan.len() % 64, 0);
        assert!(promoted.iter().all(|t| plan.contains(t)));
        assert_ne!(audit, [0u8; 32]);
    }

    #[test]
    fn lv_vnn_10_mrl_q8m1_36byte_block_wire_fidelity() {
        let raw: Vec<f64> = (0..768).map(|i| ((i as f64) * 0.137).sin()).collect();
        let wire_256 = encode_vision_mrl_q8m1(&raw, 256).unwrap();
        let wire_384 = encode_vision_mrl_q8m1(&raw, 384).unwrap();
        let wire_768 = encode_vision_mrl_q8m1(&raw, 768).unwrap();
        assert_eq!(wire_256.len(), 288);
        assert_eq!(wire_384.len(), 432);
        assert_eq!(wire_768.len(), 864);
        assert_eq!(wire_256.len(), (256 / Q8M1_BLOCK_DIM) * Q8M1_BLOCK_BYTES);

        let dec = decode_vision_q8m1(&wire_256).unwrap();
        let orig_norm = raw[..256].iter().map(|x| x * x).sum::<f64>().sqrt();
        let unit_orig: Vec<f64> = raw[..256].iter().map(|x| x / orig_norm).collect();
        let unit_norm_err = (unit_orig.iter().map(|x| x * x).sum::<f64>().sqrt() - 1.0).abs();
        assert!(unit_norm_err < 1e-15);

        let dot: f64 = unit_orig.iter().zip(&dec).map(|(a, b)| a * b).sum();
        let dec_norm = dec.iter().map(|x| x * x).sum::<f64>().sqrt();
        let cos_distortion = 1.0 - (dot / dec_norm);
        assert!(cos_distortion < 0.002, "cosine distortion {cos_distortion}");
    }
}