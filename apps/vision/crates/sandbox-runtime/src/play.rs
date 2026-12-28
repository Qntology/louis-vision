//! 스스로 놀기: `minecraft_like` 세계에서 놀이꾼이 일인칭 그림만 보고 13단 사다리를 오릅니다.
//!
//! 놀이꾼은 세계에 정답을 묻지 않습니다. 그림을 읽는 눈은 둘입니다: EmbeddingGemma 2 가 있으면 프로그램에 든 배운 눈([`Runtime::game_eyes_at`])이고, 없으면
//! sandbox-game 안의 색 규칙입니다. 새 전술은 걷는 중의 그림도 잘 읽는 배운 눈에서만 이득이라, 색 규칙은 처음 전술로 놉니다.
use std::path::PathBuf;

use candle_core::Device;
use sandbox_game::fps::{Light, Pose};
use sandbox_game::learned_view::{LearnedView, LookReader};
use sandbox_game::observer::{run_ladder_live_reader, run_ladder_live_with, Tactics};
use sandbox_game::stereo_view::StereoColumn;
use sandbox_game::GameFrame;
use serde_json::{json, Value};

use crate::driver::truth_reads_on_control_path;
use crate::runtime::Runtime;

/// 놀이의 한 틱은 0.1초입니다
const DEFAULT_TICKS: u64 = 6_000;
const MOST_TICKS: u64 = 36_000;

/// 배운 눈으로 놀 때의 전술 (판정 기록 IL-026, IL-029)
fn practised() -> Tactics {
    Tactics { natural_only: true, persist: true, track: true, rove: true, wary: true, alert: true, ..Tactics::default() }
}

/// 놀이꾼의 눈
#[derive(Default)]
pub(crate) enum GameEyes {
    #[default]
    Rules,
    /// 여기 있는 배운 눈을 첫 놀이 때 엽니다
    At { gemma: PathBuf, reader: Option<PathBuf>, device: Device },
    Learned(Box<dyn LookReader + Send>),
}

/// EmbeddingGemma 2 의 앞 층과 칸 판독기. 한 장을 읽는 데 든 시간만큼 놀이의 시간도 흐릅니다
struct LearnedEyes(LearnedView);

impl LookReader for LearnedEyes {
    fn read(&mut self, shots: &[(GameFrame, Pose)]) -> (Vec<StereoColumn>, u64) {
        let columns = self.0.columns(shots).unwrap_or_else(|e| {
            eprintln!("[PLAY EYES] 그림을 읽지 못했습니다: {e:#}");
            Vec::new()
        });
        let picture_ms = self.0.total_ms / self.0.pictures.max(1) as f64;
        (columns, ((picture_ms / 100.0).ceil() as u64).max(1))
    }

    fn warm_up(&mut self) {
        if let Err(e) = self.0.warm_up() {
            eprintln!("[PLAY EYES] 눈을 데우지 못했습니다: {e:#}");
        }
    }
}

/// 새로 연 눈. 기계가 첫 그림에 들이는 몇 초가 첫 판의 생각한 시간이 되지 않게, 놀기 전에 한 번 데웁니다
fn opened(mut eyes: Box<dyn LookReader + Send>) -> GameEyes {
    eyes.warm_up();
    GameEyes::Learned(eyes)
}

impl Runtime {
    /// 배운 눈의 자리: `gemma` 폴더와, 프로그램에 든 것 대신 쓸 칸 판독기 `reader`. 이미 열었으면 그대로 둡니다
    pub fn game_eyes_at(&mut self, gemma: PathBuf, reader: Option<PathBuf>, device: Device) {
        self.battle_senses_on(device.clone());
        if !matches!(self.game_eyes, GameEyes::Learned(_)) {
            self.game_eyes = GameEyes::At { gemma, reader, device };
        }
    }

    /// battleground 의 눈과 귀. 프로그램 안에 있어 받을 모델이 없습니다. 이미 열었으면 그대로 둡니다
    pub fn battle_senses_on(&mut self, device: Device) {
        if !matches!(self.battle_senses, crate::battle::BattleSenses::Learned(_)) {
            self.battle_senses = crate::battle::BattleSenses::On(device);
        }
    }

    /// `game_play { ticks, trace }`: 지금 게임을 이어서 스스로 놉니다. 마일스톤과 멈춘 까닭을 돌려줍니다.
    /// `trace` 는 본 것과 실제로 있던 것을 나란히 적습니다(재기 위한 기록이고, 놀이꾼은 읽지 않습니다).
    pub fn api_game_play(&mut self, args: &Value) -> Result<Value, String> {
        self.refuse_during_test()?;
        let ticks = args.get("ticks").and_then(Value::as_u64).unwrap_or(DEFAULT_TICKS).clamp(1, MOST_TICKS);
        if self.game.is_none() {
            return Err("minecraft_like 프로필이 아닙니다 (world_new 에 profile=minecraft_like 필요)".into());
        }
        if let GameEyes::At { gemma, reader, device } = &self.game_eyes {
            self.game_eyes = match reader.as_ref().map_or_else(|| LearnedView::own(gemma, device), |reader| LearnedView::load(gemma, None, reader, device)) {
                Ok(view) => opened(Box::new(LearnedEyes(view))),
                Err(e) => {
                    eprintln!("[PLAY EYES] 배운 눈을 열지 못해 색 규칙으로 봅니다: {e:#}");
                    GameEyes::Rules
                }
            };
        }
        let trace = args.get("trace").and_then(Value::as_bool).unwrap_or(false);
        let game = self.game.as_mut().expect("checked above");
        let (until, peeked) = (game.tick + ticks, truth_reads_on_control_path());
        let light = Light { seed: args.get("seed").and_then(Value::as_u64).unwrap_or(game.tick + 1), min_level: 0.5, noise: 8 };
        let (eyes, report) = match &mut self.game_eyes {
            GameEyes::Learned(eyes) => ("learned", run_ladder_live_reader(game, until, light, Tactics { trace, ..practised() }, eyes.as_mut())),
            _ => ("rules", run_ladder_live_with(game, until, light, Tactics { trace, ..Tactics::default() })),
        };
        eprintln!("[PLAY] {eyes} eyes, tick {}, health {:.0}, {} of {} rungs, stop {:?}", game.tick, game.player.health, game.milestones.reached_count, game.milestones.ladder_len, report.stop);
        Ok(json!({
            "ok": true, "eyes": eyes, "tick": game.tick, "health": game.player.health, "score_pct": game.milestones.score_pct,
            "milestones_reached": game.milestones.reached_count, "ladder_len": game.milestones.ladder_len, "next": game.milestones.next.map(|m| m.id()),
            "truth_reads": truth_reads_on_control_path() - peeked, "agent": report,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::RuntimeConfig;

    fn runtime(profile: &str) -> Runtime {
        let mut rt = Runtime::new(RuntimeConfig::default(), sandbox_core_lexicon(), None).expect("runtime");
        rt.api_call("world_new", &json!({"seed": 3, "size": 32, "profile": profile})).expect("world");
        rt
    }

    fn sandbox_core_lexicon() -> &'static str {
        include_str!("../../../data/world_lexicon.json")
    }

    #[test]
    fn the_player_plays_by_itself_and_asks_nobody() {
        let mut rt = runtime("minecraft_like");
        let told = rt.api_call("game_play", &json!({"ticks": 900})).expect("play");
        assert_eq!((&told["eyes"], &told["truth_reads"]), (&json!("rules"), &json!(0)), "{told}");
        assert!(told["agent"]["actions"].as_u64().unwrap() > 0 && told["tick"].as_u64().unwrap() > 0, "{told}");
        let more = rt.api_call("game_play", &json!({"ticks": 300})).expect("goes on");
        assert!(more["tick"].as_u64() >= told["tick"].as_u64() && more["milestones_reached"].as_u64() >= told["milestones_reached"].as_u64(), "같은 게임을 잇는다");
    }

    #[test]
    fn learned_eyes_are_used_when_they_are_there() {
        struct Blind(std::sync::Arc<std::sync::atomic::AtomicU32>);
        impl LookReader for Blind {
            fn read(&mut self, _: &[(GameFrame, Pose)]) -> (Vec<StereoColumn>, u64) {
                self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                (Vec::new(), 1)
            }
        }
        let looks = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let mut rt = runtime("minecraft_like");
        rt.game_eyes = GameEyes::Learned(Box::new(Blind(looks.clone())));
        rt.game_eyes_at("elsewhere".into(), None, Device::Cpu);
        let told = rt.api_call("game_play", &json!({"ticks": 200})).expect("play");
        assert_eq!(told["eyes"], "learned");
        assert!(looks.load(std::sync::atomic::Ordering::Relaxed) > 0, "그림은 배운 눈에게 간다");
    }

    #[test]
    fn eyes_are_warm_before_the_first_game() {
        struct Notes(std::sync::Arc<std::sync::Mutex<Vec<&'static str>>>);
        impl LookReader for Notes {
            fn read(&mut self, _: &[(GameFrame, Pose)]) -> (Vec<StereoColumn>, u64) {
                self.0.lock().unwrap().push("look");
                (Vec::new(), 1)
            }
            fn warm_up(&mut self) {
                self.0.lock().unwrap().push("warm");
            }
        }
        let notes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let mut rt = runtime("minecraft_like");
        rt.game_eyes = opened(Box::new(Notes(notes.clone())));
        for _ in 0..2 {
            rt.api_call("game_play", &json!({"ticks": 60})).expect("play");
        }
        let notes = notes.lock().unwrap();
        assert_eq!((notes[0], notes.iter().filter(|note| **note == "warm").count()), ("warm", 1), "한 번만, 처음 보기 전에");
        assert!(notes.len() > 1);
    }

    #[test]
    fn eyes_that_cannot_be_opened_leave_the_rules() {
        for reader in [None, Some("nowhere/column_reader.safetensors".into())] {
            let mut rt = runtime("minecraft_like");
            rt.game_eyes_at("nowhere".into(), reader, Device::Cpu);
            assert_eq!(rt.api_call("game_play", &json!({"ticks": 50})).expect("play")["eyes"], "rules");
        }
    }

    #[test]
    fn there_is_no_game_in_the_default_world() {
        assert!(runtime("default").api_call("game_play", &json!({})).unwrap_err().contains("minecraft_like"));
    }
}
