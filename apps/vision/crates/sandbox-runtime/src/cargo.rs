use sandbox_core::balance::{FeedForward, Source};
use serde::Serialize;
use sandbox_world::kinds::MIN_PIECE;
use sandbox_world::nav::Goal;
use sandbox_world::world::{DropItem, Heft, HeftStop, AMOUNT_EPS};
use sandbox_world::{amount_text, World};

/// The load the body felt on a drop when it hefted it (`sds::Provenance::Experience`): the load
/// at lift-off, or, when the drop did not come up, the largest load held, a lower bound. The cargo
/// decision takes the load from here and from nowhere else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeltLoad {
    kg: f32,
    amount: f32,
    lifted: bool,
    stop: Option<HeftStop>,
    cargo_kg: f32,
}

impl From<Heft> for FeltLoad {
    fn from(h: Heft) -> Self {
        FeltLoad { kg: h.kg, amount: h.amount, lifted: h.lifted, stop: h.stop, cargo_kg: h.cargo_kg }
    }
}

impl FeltLoad {
    /// The load felt (kg).
    pub fn kg(&self) -> f32 {
        self.kg
    }

    /// Whether the drop came up.
    pub fn lifted(&self) -> bool {
        self.lifted
    }

    /// What ended the loading short of lift-off.
    pub fn stop(&self) -> Option<HeftStop> {
        self.stop
    }

    /// The amount of the drop that was hefted.
    pub fn amount(&self) -> f32 {
        self.amount
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CargoAction {
    Take,
    Shuttle,
    Split { portion: f32 },
    Refuse,
}

impl CargoAction {
    pub fn conservativeness(&self) -> u8 {
        match self {
            CargoAction::Take => 0,
            CargoAction::Shuttle => 1,
            CargoAction::Split { .. } => 2,
            CargoAction::Refuse => 3,
        }
    }

    pub fn key(&self) -> &'static str {
        match self {
            CargoAction::Take => "take",
            CargoAction::Shuttle => "shuttle",
            CargoAction::Split { .. } => "split",
            CargoAction::Refuse => "refuse",
        }
    }

    pub fn label_ko(&self) -> String {
        match self {
            CargoAction::Take => "그대로 들기".into(),
            CargoAction::Shuttle => "먼저 운반하고 돌아오기".into(),
            CargoAction::Split { portion } => format!("쪼개서 {:.0}%만 들기", portion * 100.0),
            CargoAction::Refuse => "들 수 없음".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CargoGate {
    pub id: &'static str,
    pub label_ko: &'static str,
    pub value: f32,
    pub limit: f32,
    pub unit: &'static str,
    pub severity: u8,
    pub action: CargoAction,
    pub message: String,
}

impl CargoGate {
    pub fn passed(&self) -> bool {
        self.severity < 2
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CargoCtx {
    pub quest_cargo_kg: f32,
    pub destination: Option<(f32, f32)>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CargoDecision {
    pub item: String,
    pub amount: f32,
    pub gates: Vec<CargoGate>,
    pub rule_action: CargoAction,
    pub action: CargoAction,
    pub portion: f32,
    pub reasons: Vec<String>,
    pub summary_ko: String,
    pub code: Option<&'static str>,
}

fn gate(id: &'static str, label_ko: &'static str, value: f32, limit: f32, unit: &'static str, severity: u8, action: CargoAction, message: String) -> CargoGate {
    CargoGate { id, label_ko, value, limit, unit, severity, action, message }
}

/// The gates on taking `share` of `d` (1.0 for the whole drop) with `cargo_kg` aboard, judged on
/// the load `felt` when the drop was hefted. A whole drop that did not come up, at the cargo it was
/// hefted with or more, fails the limit that stopped it, whatever the lower bound would allow.
fn gates_for(w: &World, d: &DropItem, share: f32, cargo_kg: f32, ctx: &CargoCtx, felt: &FeltLoad) -> Vec<CargoGate> {
    let spec = d.kind.spec();
    let amount = d.amount * share;
    let kg = felt.kg * share;
    let split = if spec.divisible { CargoAction::Split { portion: 0.5 } } else { CargoAction::Refuse };
    let beyond = !felt.lifted && share == 1.0 && cargo_kg >= felt.cargo_kg - 1e-6;
    let stopped = |s: HeftStop| beyond && felt.stop == Some(s);
    let unlifted = format!(" · 들리지 않음 (≥ {} kg)", fmt_kg(kg));
    let mut out = Vec::new();
    let g = w.grasp_for_kg(d.kind, amount, kg);
    let both = 2.0 * g.margin;
    let slip = stopped(HeftStop::Slip);
    let sev = if both < 1.0 || slip { 3 } else if g.margin < 1.2 { 1 } else { 0 };
    let how = if g.stable { String::new() } else if both >= 1.0 { format!(" · 두 손이면 {both:.2}") } else { String::new() };
    out.push(gate(
        "grip",
        "손 마찰",
        if g.stable { g.margin } else { both },
        1.0,
        "×",
        sev,
        if sev >= 2 { split } else { CargoAction::Take },
        format!("마찰 용량 / 필요 힘 {:.2}{how} ({} {} kg){}", g.margin, spec.label_ko, fmt_kg(kg), if slip { unlifted.as_str() } else { "" }),
    ));
    let ff = FeedForward { enabled: w.ff_enabled, gain: w.ff_gains.get(&Source::ArmLift).copied().unwrap_or(1.0) };
    let (rep, two) = w.body.lift(kg, cargo_kg, &ff, w.grip_capacity_for_kg(d.kind, amount, kg));
    let worst = rep.worst().map_or(0.0, |j| j.peak_ratio);
    let joint = rep.worst().map(|j| j.joint.clone()).unwrap_or_default();
    let stall = stopped(HeftStop::Stall);
    let sev = if !rep.feasible || stall { 3 } else if worst > 0.9 || rep.margin < 0.1 { 1 } else { 0 };
    out.push(gate(
        "lift",
        "팔 토크·균형",
        worst,
        1.0,
        "피크비",
        sev,
        if sev >= 2 { split } else { CargoAction::Take },
        format!(
            "{}{} 피크 대비 {:.0}% · 균형 여유 {:.2}{}{}",
            if two { "두 팔 · " } else { "" },
            joint,
            worst * 100.0,
            rep.margin,
            rep.limiting.as_ref().filter(|_| !rep.feasible).map(|l| format!(" · 한계 {l}")).unwrap_or_default(),
            if stall { unlifted.as_str() } else { "" }
        ),
    ));
    let cap = w.capacity_kg();
    let total = cargo_kg + kg;
    let foreign = (cargo_kg - ctx.quest_cargo_kg).max(0.0);
    let (sev, act) = if total <= cap + 1e-4 {
        (if total > 0.9 * cap { 1 } else { 0 }, CargoAction::Take)
    } else if kg + foreign <= cap + 1e-4 && ctx.quest_cargo_kg > AMOUNT_EPS && ctx.destination.is_some() {
        (2, CargoAction::Shuttle)
    } else if kg > cap - foreign + 1e-4 && foreign < 1e-3 {
        (3, split)
    } else {
        (3, CargoAction::Refuse)
    };
    out.push(gate("capacity", "적재 한도", total, cap, "kg", sev, act, format!("실은 {} + {} kg / 한도 {} kg{}", fmt_kg(cargo_kg), fmt_kg(kg), fmt_kg(cap), if foreign > 1e-3 { format!(" (이 퀘스트와 무관한 짐 {} kg)", fmt_kg(foreign)) } else { String::new() })));
    if let Some((x, z)) = ctx.destination {
        let empty = w.plan_route(Goal::Within { x, z, reach_m: 1.1 }).is_some();
        if empty {
            let spec = w.drive_spec_for(total);
            let blocked: std::collections::HashSet<(usize, usize)> = w.nodes.iter().filter_map(|n| w.terrain.cell_of(n.x, n.z)).collect();
            let start = w.terrain.cell_of(w.agent.x, w.agent.z).unwrap_or((0, 0));
            let loaded = sandbox_world::nav::plan(&spec, &w.terrain, &|a, b| blocked.contains(&(a, b)), start, Goal::Within { x, z, reach_m: 1.1 }).is_some();
            let sev = if loaded { 0 } else { 3 };
            let act = if loaded { CargoAction::Take } else if ctx.quest_cargo_kg > AMOUNT_EPS { CargoAction::Shuttle } else { split };
            out.push(gate("route", "짐 실은 경로", spec.max_slope_deg, 0.0, "°", sev, act, format!("{} kg를 싣고 갈 수 있는 경사 {:.0}°·턱 {:.0} cm (지면마다 마찰·구동력 한계 따로){}", fmt_kg(total), spec.max_slope_deg, spec.max_step_m * 100.0, if loaded { "" } else { " — 목적지까지 길이 없음" })));
        }
    }
    out
}

fn fmt_kg(kg: f32) -> String {
    format!("{kg:.1}")
}

pub fn rule_action(gates: &[CargoGate]) -> CargoAction {
    let worst = gates.iter().map(|g| g.severity).max().unwrap_or(0);
    if worst < 2 {
        return CargoAction::Take;
    }
    gates.iter().filter(|g| g.severity == worst).map(|g| g.action).max_by_key(|a| a.conservativeness()).unwrap_or(CargoAction::Take)
}

/// The cargo decision on `d` as the body would heft it here and now (`World::lift_off`). Adds no
/// reach or topple refusal and checks no touch, so it is for tests and tools: a controller hefts
/// with `World::heft` and calls `decide_felt`, and the source guard keeps this out of the decision
/// files.
pub fn decide(w: &World, d: &DropItem, ctx: &CargoCtx) -> CargoDecision {
    decide_felt(w, d, ctx, &FeltLoad::from(w.lift_off(d)))
}

/// Take, Shuttle, Split or Refuse for `d`, judged on the load `felt` when it was hefted. A part of
/// the drop is taken as its share of that load, a lower bound when the drop did not come up, and
/// is hefted again when its turn comes.
pub fn decide_felt(w: &World, d: &DropItem, ctx: &CargoCtx, felt: &FeltLoad) -> CargoDecision {
    let cargo = w.carried_kg();
    let gates = gates_for(w, d, 1.0, cargo, ctx, felt);
    let rule = rule_action(&gates);
    let reasons: Vec<String> = gates.iter().filter(|g| g.severity >= 2).map(|g| format!("[{}] {}", g.label_ko, g.message)).collect();
    let spec = d.kind.spec();
    let name = spec.label_ko;
    let mut out = CargoDecision { item: d.kind.id().into(), amount: d.amount, gates: gates.clone(), rule_action: rule, action: CargoAction::Take, portion: 1.0, reasons, summary_ko: String::new(), code: None };
    if rule == CargoAction::Take {
        out.summary_ko = format!("{name} {}개를 그대로 듭니다", amount_text(d.amount));
        return out;
    }
    let passes = |gs: &[CargoGate]| gs.iter().all(|g| g.passed());
    let foreign = (cargo - ctx.quest_cargo_kg).max(0.0);
    if ctx.destination.is_some() && ctx.quest_cargo_kg > AMOUNT_EPS && passes(&gates_for(w, d, 1.0, foreign, ctx, felt)) {
        out.action = CargoAction::Shuttle;
        out.summary_ko = format!("{name} {}개를 더 실을 수 없어 먼저 실은 짐을 운반하고 돌아옵니다", amount_text(d.amount));
        return out;
    }
    let blocked_by_foreign = gates.iter().any(|g| g.id == "capacity" && g.severity >= 2 && g.action == CargoAction::Refuse);
    if spec.divisible && !blocked_by_foreign {
        let mut portion = 0.5f32;
        while d.amount * portion >= MIN_PIECE - AMOUNT_EPS {
            if passes(&gates_for(w, d, portion, cargo, ctx, felt)) {
                out.action = CargoAction::Split { portion };
                out.portion = portion;
                let at_least = if felt.lifted { "" } else { "≥ " };
                out.summary_ko = format!("{name} {}개는 {} — 쪼개서 {:.0}%({at_least}{} kg)만 들고 나릅니다", amount_text(d.amount), gates.iter().filter(|g| g.severity >= 2).map(|g| g.label_ko).collect::<Vec<_>>().join("·") + " 초과", portion * 100.0, fmt_kg(felt.kg * portion));
                return out;
            }
            if ctx.destination.is_some() && ctx.quest_cargo_kg > AMOUNT_EPS && passes(&gates_for(w, d, portion, foreign, ctx, felt)) {
                out.action = CargoAction::Shuttle;
                out.summary_ko = format!("{name}을(를) 쪼개도 지금은 실을 자리가 없어 먼저 운반하고 돌아옵니다");
                return out;
            }
            portion *= 0.5;
        }
    }
    out.action = CargoAction::Refuse;
    let worst = gates.iter().filter(|g| g.severity >= 2).max_by_key(|g| g.severity);
    out.code = worst.map(|g| match g.id {
        "grip" => "grasp_unstable",
        "lift" => "lift_overload",
        "route" => "route_loaded",
        _ => "capacity_exceeded",
    });
    out.summary_ko = match worst {
        Some(g) if g.id == "capacity" && foreign > 1e-3 => format!("적재 한도를 넘습니다 — {} (먼저 '내려놔' 명령으로 무관한 짐을 내려놓으세요)", g.message),
        Some(g) if g.id == "capacity" => format!("적재 한도를 넘습니다 — {}", g.message),
        Some(g) => format!("{name}을(를) 들 수 없습니다 — [{}] {}{}", g.label_ko, g.message, if spec.divisible { " (가장 작은 조각도 안 됨)" } else { " (쪼갤 수 없는 물건)" }),
        None => format!("{name}을(를) 들 수 없습니다"),
    };
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_core::{BaseKind, BodyPlan, FingerCount, SandboxConfig, Tier};
    use sandbox_world::{ItemKind, WorldConfig};

    fn world(body: BodyPlan, base: BaseKind, fingers: FingerCount) -> World {
        let mut hand = SandboxConfig::preset(fingers);
        hand.base = base;
        World::new(WorldConfig { seed: 7, cells: 64, sandbox: hand, body, ..WorldConfig::default() }).unwrap()
    }

    fn piece(w: &World, kind: ItemKind, amount: f32) -> DropItem {
        DropItem { amount, ..DropItem::whole(900, kind, w.agent.x + 0.4, w.agent.z) }
    }

    fn felt(kg: f32, amount: f32, lifted: bool, stop: Option<HeftStop>, cargo_kg: f32) -> FeltLoad {
        FeltLoad { kg, amount, lifted, stop, cargo_kg }
    }

    #[test]
    fn the_cargo_decision_follows_what_was_felt_not_the_item_table() {
        let none = CargoCtx { quest_cargo_kg: 0.0, destination: None };
        let w = world(BodyPlan { arm: Tier::Budget, ..BodyPlan::default() }, BaseKind::Wheel, FingerCount::Five);
        let stone = piece(&w, ItemKind::Stone, 1.0);
        assert!(matches!(decide(&w, &stone, &none).action, CargoAction::Split { .. }));
        let light = decide_felt(&w, &stone, &none, &felt(0.3, 1.0, true, None, w.carried_kg()));
        assert_eq!(light.action, CargoAction::Take, "a stone felt at 0.3 kg is taken: {light:?}");

        let w = world(BodyPlan::default(), BaseKind::Wheel, FingerCount::Five);
        let coal = piece(&w, ItemKind::Coal, 1.0);
        assert_eq!(decide(&w, &coal, &none).action, CargoAction::Take);
        let heavy = decide_felt(&w, &coal, &none, &felt(40.0, 1.0, false, Some(HeftStop::Stall), w.carried_kg()));
        assert_ne!(heavy.action, CargoAction::Take, "coal that stalled the arms at 40 kg is not taken: {heavy:?}");
        let lift = heavy.gates.iter().find(|g| g.id == "lift").expect("a lift gate");
        assert!(lift.severity >= 2 && lift.message.contains("들리지 않음"), "{lift:?}");
    }

    #[test]
    fn a_drop_whose_grip_gave_way_before_lift_off_is_not_taken() {
        let none = CargoCtx { quest_cargo_kg: 0.0, destination: None };
        let w = world(BodyPlan::default(), BaseKind::Wheel, FingerCount::Five);
        let coal = piece(&w, ItemKind::Coal, 1.0);
        let held = 0.5 * ItemKind::Coal.spec().mass_kg;
        let slipped = decide_felt(&w, &coal, &none, &felt(held, 1.0, false, Some(HeftStop::Slip), w.carried_kg()));
        assert_ne!(slipped.action, CargoAction::Take, "a grip that slipped at half the load is not a take: {slipped:?}");
        let grip = slipped.gates.iter().find(|g| g.id == "grip").expect("a grip gate");
        assert!(grip.severity >= 2 && grip.message.contains("들리지 않음"), "the grip gate carries the slip: {grip:?}");
        let lifted = decide_felt(&w, &coal, &none, &felt(held, 1.0, true, None, w.carried_kg()));
        assert_eq!(lifted.action, CargoAction::Take, "the same load lifted is taken: {lifted:?}");
    }

    #[test]
    fn a_drop_that_did_not_lift_is_still_shuttled_when_cargo_is_the_reason() {
        let mut w = world(BodyPlan::standard(), BaseKind::Track, FingerCount::Five);
        let log = ItemKind::Log.spec().mass_kg;
        let n = (w.capacity_kg() / log).floor();
        w.agent.carried.push((ItemKind::Log, n));
        let dest = Some((w.waypoints[1].x, w.waypoints[1].z));
        let ctx = CargoCtx { quest_cargo_kg: n * log, destination: dest };
        let d = decide_felt(&w, &piece(&w, ItemKind::Log, 1.0), &ctx, &felt(0.9 * log, 1.0, false, Some(HeftStop::Stall), w.carried_kg()));
        assert_eq!(d.action, CargoAction::Shuttle, "unloaded, the body holds what it held loaded: {d:?}");
    }

    #[test]
    fn a_light_piece_is_taken_whole() {
        let w = world(BodyPlan::default(), BaseKind::Wheel, FingerCount::Five);
        let d = decide(&w, &piece(&w, ItemKind::Coal, 1.0), &CargoCtx { quest_cargo_kg: 0.0, destination: None });
        assert_eq!(d.action, CargoAction::Take, "{d:?}");
        assert!(d.gates.iter().all(|g| g.passed()));
    }

    #[test]
    fn a_stone_too_heavy_for_budget_arms_is_split_and_a_log_is_refused() {
        let w = world(BodyPlan { arm: Tier::Budget, ..BodyPlan::default() }, BaseKind::Wheel, FingerCount::Five);
        let stone = decide(&w, &piece(&w, ItemKind::Stone, 1.0), &CargoCtx { quest_cargo_kg: 0.0, destination: None });
        match stone.action {
            CargoAction::Split { portion } => assert!(portion <= 0.5 && portion >= MIN_PIECE),
            other => panic!("{other:?}: {stone:?}"),
        }
        assert!(stone.gates.iter().any(|g| g.id == "lift" && g.severity >= 2), "the arms are the reason");
        let log = decide(&w, &piece(&w, ItemKind::Log, 1.0), &CargoCtx { quest_cargo_kg: 0.0, destination: None });
        assert_eq!(log.action, CargoAction::Refuse);
        assert_eq!(log.code, Some("lift_overload"));
    }

    #[test]
    fn a_full_bay_of_quest_cargo_makes_a_trip_and_foreign_cargo_refuses() {
        let mut w = world(BodyPlan::standard(), BaseKind::Track, FingerCount::Five);
        let cap = w.capacity_kg();
        let log = ItemKind::Log.spec().mass_kg;
        let n = (cap / log).floor();
        assert!(n >= 1.0, "a tracked mid robot carries a log ({cap} kg)");
        w.agent.carried.push((ItemKind::Log, n));
        let dest = Some((w.waypoints[1].x, w.waypoints[1].z));
        let d = decide(&w, &piece(&w, ItemKind::Log, 1.0), &CargoCtx { quest_cargo_kg: n * log, destination: dest });
        assert_eq!(d.action, CargoAction::Shuttle, "{d:?}");
        let d = decide(&w, &piece(&w, ItemKind::Log, 1.0), &CargoCtx { quest_cargo_kg: 0.0, destination: dest });
        assert_eq!(d.action, CargoAction::Refuse);
        assert_eq!(d.code, Some("capacity_exceeded"));
        assert!(d.summary_ko.contains("적재 한도"), "{}", d.summary_ko);
    }
}
