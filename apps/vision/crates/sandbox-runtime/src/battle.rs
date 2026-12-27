//! `battleground` 프로필: 한 사람이 봇들과 겨룹니다. 놀이꾼이 받는 것은 화면과 소리뿐이고, 답은 키와 마우스입니다.
//! 정답(`battle_truth`)은 재는 쪽만 읽습니다.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use sandbox_game::battleground::player::Walker;
use sandbox_game::battleground::{Battle, BattleConfig, Shown, StepInput, AUDIO_RATE};
use sandbox_game::GameProfile;
use serde_json::{json, Value};

use crate::runtime::Runtime;

/// 놀이의 상한: 게임 시간 40분
const MOST_STEPS: u64 = 40 * 60 * 30;
const NOT_HERE: &str = "battleground 프로필이 아닙니다 (world_new 에 profile=battleground 필요)";

pub(crate) struct Match {
    game: Battle,
    walker: Walker,
}

fn shown_json(shown: &Shown) -> Value {
    let audio: Vec<u8> = shown.audio.iter().flat_map(|v| v.to_le_bytes()).collect();
    json!({
        "ok": true, "step": shown.step, "over": shown.over,
        "width": shown.frame.width, "height": shown.frame.height, "format": "rgb8", "rgb_base64": STANDARD.encode(&shown.frame.rgb),
        "audio_rate": AUDIO_RATE, "audio_channels": 2, "audio_format": "s16le", "audio_base64": STANDARD.encode(&audio),
    })
}

impl Runtime {
    pub(crate) fn new_battle(&self) -> Option<Match> {
        (self.cfg.profile == GameProfile::Battleground).then(|| Match { game: Battle::new(self.cfg.seed, BattleConfig::default()), walker: Walker::default() })
    }

    /// `battle_act { chunk: [{keys, buttons, dx, dy, scroll, repeat}] }`: 한 번에 1~300걸음(한 걸음 1/30초). 끝난 뒤의 화면과 그동안의 소리를 돌려줍니다.
    /// 빈 `chunk` 는 걸음 없이 지금 화면만 보여 줍니다.
    pub fn api_battle_act(&mut self, args: &Value) -> Result<Value, String> {
        let battle = self.battle.as_mut().ok_or(NOT_HERE)?;
        let chunk: Vec<StepInput> = match args.get("chunk") {
            Some(c) => serde_json::from_value(c.clone()).map_err(|e| format!("chunk 를 읽을 수 없습니다: {e}"))?,
            None => Vec::new(),
        };
        if chunk.is_empty() {
            let game = &battle.game;
            return Ok(shown_json(&Shown { step: game.step, frame: game.frame(), audio: Vec::new(), over: game.over() }));
        }
        battle.game.act(&chunk).map(|shown| shown_json(&shown))
    }

    /// `battle_play { steps }`: 지금 판을 이어서 스스로 놉니다.
    pub fn api_battle_play(&mut self, args: &Value) -> Result<Value, String> {
        self.refuse_during_test()?;
        let steps = args.get("steps").and_then(Value::as_u64).unwrap_or(MOST_STEPS).clamp(1, MOST_STEPS);
        let Match { game, walker } = self.battle.as_mut().ok_or(NOT_HERE)?;
        let (until, mut acts) = (game.step + steps, 0u64);
        while !game.over() && game.step < until {
            let act = walker.decide(&game.frame());
            game.act(&act)?;
            acts += 1;
        }
        let truth = game.truth();
        eprintln!("[BATTLE] walker, step {}, {acts} acts, place {}, {} kills, {} points", game.step, truth.place, truth.kills, truth.points);
        Ok(json!({"ok": true, "player": "walker", "acts": acts, "over": game.over(), "result": truth}))
    }

    /// 재기 위한 정답. 놀이꾼의 길에서는 읽지 않습니다.
    pub fn api_battle_truth(&self) -> Result<Value, String> {
        let battle = self.battle.as_ref().ok_or(NOT_HERE)?;
        serde_json::to_value(battle.game.truth()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::RuntimeConfig;

    fn runtime(profile: &str) -> Runtime {
        let mut rt = Runtime::new(RuntimeConfig::default(), include_str!("../../../data/world_lexicon.json"), None).expect("runtime");
        rt.api_call("world_new", &json!({"seed": 3, "size": 32, "profile": profile})).expect("world");
        rt
    }

    #[test]
    fn an_act_brings_back_a_picture_and_its_sound_and_nothing_else() {
        let mut rt = runtime("battleground");
        let shown = rt.api_call("battle_act", &json!({"chunk": [{"keys": ["w"], "repeat": 30}]})).unwrap();
        assert_eq!((shown["step"].as_u64(), shown["width"].as_u64(), shown["height"].as_u64()), (Some(30), Some(1024), Some(576)));
        assert_eq!(STANDARD.decode(shown["audio_base64"].as_str().unwrap()).unwrap().len(), 32_000 * 4);
        let names: Vec<&String> = shown.as_object().unwrap().keys().collect();
        assert!(!names.iter().any(|n| ["health", "place", "alive", "x", "z"].contains(&n.as_str())), "{names:?}");
        assert!(rt.api_call("battle_act", &json!({"chunk": [{"dx": 600}]})).is_err());
        assert!(rt.api_call("game_snapshot", &json!({})).is_err());
    }

    #[test]
    fn the_app_plays_a_whole_match_and_other_profiles_have_none() {
        let mut rt = runtime("battleground");
        let played = rt.api_call("battle_play", &json!({})).unwrap();
        assert_eq!(played["over"], true);
        assert_eq!(played["result"], rt.api_call("battle_truth", &json!({})).unwrap());
        assert!(runtime("minecraft_like").api_call("battle_play", &json!({})).unwrap_err().contains("battleground"));
    }
}
