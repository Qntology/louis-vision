//! `battleground` 프로필: 한 사람이 봇들과 겨룹니다. 놀이꾼이 받는 것은 화면과 소리뿐이고, 답은 키와 마우스입니다.
//! 정답(`battle_truth`)은 재는 쪽만 읽습니다.

use std::path::PathBuf;

use candle_core::Device;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use sandbox_game::battleground::battle_eyes::Learned;
use sandbox_game::battleground::senses::{Numb, Senses};
use sandbox_game::battleground::survivor::{play_on, Survivor, Told};
use sandbox_game::battleground::drills::{self, Drill};
use sandbox_game::battleground::{Battle, BattleConfig, Level, Shown, StepInput, AUDIO_RATE};
use sandbox_game::GameProfile;
use serde_json::{json, Value};

use crate::runtime::Runtime;

/// 놀이의 상한: 게임 시간 40분
const MOST_STEPS: u64 = 40 * 60 * 30;
fn told_of(args: &Value) -> Result<Told, String> {
    let words: Vec<&str> = args.get("told").and_then(Value::as_array).map(|t| t.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    Told::of(words).ok_or_else(|| "told 에는 people, things, ways, sounds 만 적습니다".into())
}

fn level_of(args: &Value, name: &str) -> Result<Level, String> {
    args.get(name).and_then(Value::as_str).map_or(Ok(Level::Old), |id| Level::from_id(id).ok_or_else(|| format!("{name} 은 old, low, middle, high, mixed 가운데 하나입니다")))
}

const NOT_HERE: &str = "battleground 프로필이 아닙니다 (world_new 에 profile=battleground 필요)";

pub(crate) struct Match {
    game: Battle,
    player: Survivor,
}

/// 놀이꾼의 눈과 귀. 판이 바뀌어도 그대로 씁니다
#[derive(Default)]
pub(crate) enum BattleSenses {
    /// 지도와 화면의 글자만 봅니다
    #[default]
    MapOnly,
    /// 여기 있는 EmbeddingGemma 2 를 첫 판 때 엽니다
    At(PathBuf, Device),
    Learned(Box<Learned>),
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
        (self.cfg.profile == GameProfile::Battleground).then(|| Match { game: Battle::new(self.cfg.seed, BattleConfig::default()), player: Survivor::default() })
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

    /// 놀이꾼의 눈과 귀. 모델이 있으면 첫 판 때 열어 둡니다
    fn open_battle_senses(&mut self) {
        if let BattleSenses::At(gemma, device) = &self.battle_senses {
            self.battle_senses = match Learned::own(gemma, device) {
                Ok(learned) => BattleSenses::Learned(Box::new(learned)),
                Err(e) => {
                    eprintln!("[BATTLE EYES] 배운 눈과 귀를 열지 못해 지도만 봅니다: {e:#}");
                    BattleSenses::MapOnly
                }
            };
        }
    }

    /// `battle_play { steps, trace, told, bots }`: 지금 판을 이어서 스스로 놉니다.
    /// `bots` 는 봇의 난이도입니다(old, low, middle, high, mixed). 아직 시작하지 않은 판에서만 바꿀 수 있습니다.
    /// `trace` 는 느낀 것과 실제로 있던 것을 나란히 적습니다(재기 위한 기록이고, 놀이꾼은 읽지 않습니다).
    /// `told` 는 진단입니다: `["people", "things", "ways", "sounds"]` 가운데 적은 감각을 정답으로 바꿉니다. 점수가 아닙니다.
    pub fn api_battle_play(&mut self, args: &Value) -> Result<Value, String> {
        self.refuse_during_test()?;
        let steps = args.get("steps").and_then(Value::as_u64).unwrap_or(MOST_STEPS).clamp(1, MOST_STEPS);
        let trace = args.get("trace").and_then(Value::as_bool).unwrap_or(false);
        let (told, level) = (told_of(args)?, level_of(args, "bots")?);
        let seed = self.cfg.seed;
        let battle = self.battle.as_mut().ok_or(NOT_HERE)?;
        if level != battle.game.config.bots_play {
            if battle.game.step > 0 {
                return Err("이미 시작한 판의 봇은 바꿀 수 없습니다 (world_new 로 새로 시작)".into());
            }
            *battle = Match { game: Battle::new(seed, BattleConfig { bots_play: level, ..BattleConfig::default() }), player: Survivor::default() };
        }
        self.open_battle_senses();
        let mut numb = Numb;
        let senses: &mut dyn Senses = match &mut self.battle_senses {
            BattleSenses::Learned(learned) => learned.as_mut(),
            _ => &mut numb,
        };
        let Match { game, player } = self.battle.as_mut().ok_or(NOT_HERE)?;
        let until = game.step + steps;
        let acts = play_on(game, player, senses, until, told, trace)?;
        let (truth, runs) = (game.truth(), player.looks.runs);
        eprintln!(
            "[BATTLE] {} senses, step {}, {acts} acts, runs {}/{}, place {}, {} kills, {} points, {level:?} bots{}",
            senses.name(), game.step, runs.0, runs.1, truth.place, truth.kills, truth.points, if told.any() { ", told" } else { "" }
        );
        Ok(json!({"ok": true, "senses": senses.name(), "bots": level, "told": told.any(), "acts": acts, "over": game.over(), "result": truth, "looks": player.looks}))
    }

    /// `battle_drill { drill, level, seed, trace, told }`: 한 가지 기술만 떼어 재는 짧은 훈련(source, duel, house, zone)을 난이도(low, middle, high)에 맞춰 한 번 합니다.
    pub fn api_battle_drill(&mut self, args: &Value) -> Result<Value, String> {
        self.refuse_during_test()?;
        if self.battle.is_none() {
            return Err(NOT_HERE.into());
        }
        let drill = args.get("drill").and_then(Value::as_str).and_then(Drill::from_id).ok_or("drill 은 source, duel, house, zone 가운데 하나입니다")?;
        let seed = args.get("seed").and_then(Value::as_u64).ok_or("seed 가 필요합니다")?;
        let (told, level) = (told_of(args)?, level_of(args, "level")?);
        self.open_battle_senses();
        let mut numb = Numb;
        let senses: &mut dyn Senses = match &mut self.battle_senses {
            BattleSenses::Learned(learned) => learned.as_mut(),
            _ => &mut numb,
        };
        let end = drills::run(drill, seed, level, &mut Survivor::default(), senses, told, args.get("trace").and_then(Value::as_bool).unwrap_or(false))?;
        eprintln!("[BATTLE DRILL] {} senses, {} {level:?} {seed}: {}, {}{}", senses.name(), drill.id(), if end.passed { "passed" } else { "failed" }, end.how, if told.any() { ", told" } else { "" });
        Ok(json!({"ok": true, "senses": senses.name(), "told": told.any(), "end": end}))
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
        assert_eq!(played["told"], false);
        assert!(rt.api_call("battle_play", &json!({"told": ["zone"]})).is_err());
        assert_eq!(played["result"], rt.api_call("battle_truth", &json!({})).unwrap());
        assert!(rt.api_call("battle_play", &json!({"bots": "high"})).unwrap_err().contains("world_new"), "a match that has begun keeps its bots");
        let drill = rt.api_call("battle_drill", &json!({"drill": "zone", "level": "low", "seed": 4})).unwrap();
        assert!(drill["end"]["passed"].is_boolean() && drill["end"]["level"] == "low");
        assert!(rt.api_call("battle_drill", &json!({"drill": "dance", "seed": 4})).is_err());
        assert!(runtime("minecraft_like").api_call("battle_play", &json!({})).unwrap_err().contains("battleground"));
    }
}
