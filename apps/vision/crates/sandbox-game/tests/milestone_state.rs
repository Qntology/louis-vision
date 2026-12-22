//! Milestone state: ordered credit, abstain for unreached rungs and no claim for unsupported rungs.

use sandbox_game::{MilestoneId, MilestoneState, SUPPORTED_RUNG_COUNT, LADDER_LEN};

#[test]
fn fresh_state_has_no_credit_and_starts_at_the_log_rung() {
    let state = MilestoneState::new();
    assert_eq!(state.rungs.len(), LADDER_LEN);
    assert_eq!(state.supported_count as usize, SUPPORTED_RUNG_COUNT);
    assert_eq!(state.reached_count, 0);
    assert_eq!(state.score_pct, 0.0);
    assert_eq!(state.next, Some(MilestoneId::Log));
    assert!(state.rungs.iter().all(|r| !r.reached && r.reached_tick.is_none()));
}

#[test]
fn a_later_rung_never_pays_before_the_rungs_under_it() {
    let mut state = MilestoneState::new();
    // Evidence for crafting table / wooden pickaxe / cobblestone, but no log yet.
    let mut evidence = [false; LADDER_LEN];
    evidence[1] = true;
    evidence[2] = true;
    evidence[3] = true;
    let newly = state.refresh(&evidence, 10);
    assert!(newly.is_empty(), "no rung may pay before the log rung");
    assert_eq!(state.reached_count, 0);
    assert_eq!(state.score_pct, 0.0);

    // Once the log rung is satisfied, the already-true evidence behind it can be credited in order.
    evidence[0] = true;
    let newly = state.refresh(&evidence, 20);
    assert_eq!(newly, vec![MilestoneId::Log, MilestoneId::CraftingTable, MilestoneId::WoodenPickaxe, MilestoneId::Cobblestone]);
    assert_eq!(state.reached_count, 4);
    assert_eq!(state.rungs[0].reached_tick, Some(20));
    assert_eq!(state.rungs[3].reached_tick, Some(20));
    assert_eq!(state.next, Some(MilestoneId::StonePickaxe));
}

#[test]
fn all_evidence_true_still_stops_at_the_eight_supported_rungs() {
    let mut state = MilestoneState::new();
    let evidence = [true; LADDER_LEN];
    let newly = state.refresh(&evidence, 1);
    assert_eq!(newly.len(), SUPPORTED_RUNG_COUNT);
    assert_eq!(state.reached_count, 8);
    assert_eq!(state.next, Some(MilestoneId::KillHostileMob));
    assert!((state.score_pct - 61.53846153846154).abs() < 1e-9);
    for rung in state.rungs.iter().skip(SUPPORTED_RUNG_COUNT) {
        assert!(!rung.reached, "unsupported rung {} must not claim success", rung.id.id());
    }
}

#[test]
fn refresh_is_idempotent_and_does_not_overwrite_reached_tick() {
    let mut state = MilestoneState::new();
    let mut evidence = [false; LADDER_LEN];
    evidence[0] = true;
    assert_eq!(state.refresh(&evidence, 5), vec![MilestoneId::Log]);
    assert_eq!(state.refresh(&evidence, 99), Vec::<MilestoneId>::new());
    assert_eq!(state.rungs[0].reached_tick, Some(5));
}

#[test]
fn milestone_ids_match_the_public_13_rung_ladder() {
    assert_eq!(MilestoneId::ALL.len(), LADDER_LEN);
    assert_eq!(MilestoneId::ALL[0].id(), "log");
    assert_eq!(MilestoneId::ALL[8].id(), "kill_hostile_mob");
    assert_eq!(MilestoneId::ALL[12].id(), "enter_nether");
    assert!(MilestoneId::Log.supported());
    assert!(MilestoneId::IronIngot.supported());
    assert!(!MilestoneId::KillHostileMob.supported());
    assert!(!MilestoneId::EnterNether.supported());
}
