//! `battleground` 프로필: 한 사람이 봇들과 겨룹니다. 놀이꾼이 받는 것은 화면과 소리뿐이고, 답은 키와 마우스입니다.
//! 정답(`battle_truth`)은 재는 쪽만 읽습니다.

use candle_core::Device;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::hearing::{middle_of, WAYS_ROUND};
use sandbox_game::battleground::player::read_signs;
use sandbox_game::battleground::senses::{Drawn, Numb, Senses, SightKind};
use sandbox_game::battleground::squad::{Radio, MOST};
use sandbox_game::battleground::survivor::{play_on, with_others::play_together, Pace, Spent, Survivor, Told};
use sandbox_game::battleground::drills::{self, Drill};
use sandbox_game::battleground::{Battle, BattleConfig, Level, Shown, StepInput, AUDIO_RATE};
use sandbox_game::battleground::{FRAME_H, FRAME_W};
use sandbox_game::render::GameFrame;
use sandbox_game::GameProfile;
use serde_json::{json, Value};

use crate::runtime::Runtime;

/// 놀이의 상한: 게임 시간 40분
const MOST_STEPS: u64 = 40 * 60 * 30;
/// 이 PC(RX 6600)에서 혼자 돌려 잰 95% 값. `always` 의 33ms 는 서버를 오가는 시간으로 둔 가정입니다. 다른 PC라면 `[BATTLE TIME]` 을 보고 `pace` 로 줍니다
const OWN_PACE: Pace = Pace { always: 33, eyes: 40, ear: 9 };
/// 명령에 실려 온 1024x576 그림과 32kHz 스테레오 소리
fn seen_and_heard(args: &Value) -> Result<(GameFrame, Vec<i16>), String> {
    let bytes = |name: &str| args.get(name).and_then(Value::as_str).map(|s| STANDARD.decode(s).map_err(|e| format!("{name}: {e}"))).transpose();
    let rgb = bytes("rgb_base64")?.ok_or("rgb_base64 가 필요합니다")?;
    if rgb.len() != (FRAME_W * FRAME_H * 3) as usize {
        return Err(format!("그림은 {FRAME_W}x{FRAME_H} rgb8 이어야 합니다 ({} 바이트)", rgb.len()));
    }
    let audio = bytes("audio_base64")?.unwrap_or_default().chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    Ok((GameFrame { width: FRAME_W, height: FRAME_H, rgb }, audio))
}

/// 결정 하나를 이 안에 끝내야 제때입니다: 게임의 세 걸음
const IN_TIME_MS: f32 = 100.0;

fn told_of(args: &Value) -> Result<Told, String> {
    let words: Vec<&str> = args.get("told").and_then(Value::as_array).map(|t| t.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    Told::of(words).ok_or_else(|| "told 에는 people, things, ways, sounds 만 적습니다".into())
}

fn level_of(args: &Value, name: &str) -> Result<Level, String> {
    args.get(name).and_then(Value::as_str).map_or(Ok(Level::Old), |id| Level::from_id(id).ok_or_else(|| format!("{name} 은 old, low, middle, high, mixed, calm 가운데 하나입니다")))
}

/// 기다리지 않는 판(`setting: "realtime"`)에서 결정 하나에 흐르는 시간. 적지 않으면 [`OWN_PACE`]
fn pace_of(args: &Value) -> Result<Option<Pace>, String> {
    let pace = args.get("pace").map(|p| serde_json::from_value(p.clone()).map_err(|e| format!("pace 를 읽을 수 없습니다: {e}"))).transpose()?;
    match args.get("setting").and_then(Value::as_str).unwrap_or("standard") {
        "standard" if pace.is_some() => Err("pace 는 setting=realtime 에서만 씁니다".into()),
        "standard" => Ok(None),
        "realtime" => Ok(Some(pace.unwrap_or(OWN_PACE))),
        other => Err(format!("setting 은 standard, realtime 가운데 하나입니다 ({other} 아님)")),
    }
}

/// 결정에 걸린 시간의 가운데와 95%: 눈, 귀, 나머지, 모두 (ms)
fn say_spent(spent: &[Spent]) -> String {
    let of = |name: &str, ms: &dyn Fn(&Spent) -> f32| {
        let mut all: Vec<f32> = spent.iter().map(ms).filter(|v| *v > 0.05).collect();
        all.sort_by(f32::total_cmp);
        let at = |part: f32| all.get(((all.len() as f32 * part) as usize).min(all.len().saturating_sub(1))).copied().unwrap_or(0.0);
        format!("{name} {:.1} {:.1} ms ({})", at(0.5), at(0.95), all.len())
    };
    let whole = |s: &Spent| s.iter().sum::<f32>();
    let in_time = spent.iter().filter(|s| whole(s) <= IN_TIME_MS).count();
    let parts = [of("eyes", &|s| s[0]), of("ears", &|s| s[1]), of("rest", &|s| s[2]), of("all", &whole)].join(", ");
    format!("in time {in_time}/{}, {parts}", spent.len())
}

/// `rules`: `island`(지금까지의 섬), `official_screen`(주최 측이 공개한 화각, 어깨 너머 시점, 체력 막대, 단추와 회복 키를 쓰는 `official_like`), `official_green`(수풀과 풀이 숨기고 나무와 집이 더 자세한 `official_like`), `official_close`(`official_screen` 의 화면에 사람, 집, 나무, 땅, 빛을 가까이서 본 듯이 그린 것), `official_graded`(그 그림자와 색을 실제 경기의 화면에 가깝게 한 것), `field`(우리 규칙: 가슴에 단 카메라로 보고, 드론이 떠 있을 때만 바깥에서 본다. 밤 장비, 집의 등, 드론, 줄) 또는 `official_like`(비행기에서 시작, 공식 키, 4km 섬, 진짜 원의 시간표와 총알, 차. 알려진 만큼만 같습니다)
/// `mode`: 무엇으로 이기는가. `zone`(줄어드는 원 안에서 마지막까지 살아남기) 또는 `raid`(공장에서 물건을 지니고 시간 안에 나가기). 나머지 구성은 같은 게임입니다.
/// `map`: 탈출의 맵(`foundry` 등, 만들어진 것만). `hour`: `day`, `dusk`, `night`. `whole: false`: 자기장의 섬에서 가방, 부위별 체력, 배고픔, 두목, 잠긴 집을 뺍니다(기본은 모두 있는 것)
fn config_of(args: &Value) -> Result<BattleConfig, String> {
    let rules = match args.get("rules").and_then(Value::as_str).unwrap_or("island") {
        "island" => BattleConfig::default(),
        "official_like" => BattleConfig::official_like(),
        "official_screen" => BattleConfig { official_screen: true, ..BattleConfig::official_like() },
        "official_green" => BattleConfig { green: true, ..BattleConfig::official_like() },
        "official_close" => BattleConfig::official_close(),
        "official_graded" => BattleConfig { graded: true, ..BattleConfig::official_close() },
        "field" => BattleConfig::field(),
        other => return Err(format!("rules 는 island, official_like, official_screen, official_green, official_close, official_graded, field 가운데 하나입니다 ({other} 아님)")),
    };
    let rules = match args.get("mode").and_then(Value::as_str) {
        None | Some("zone") => BattleConfig { whole: rules.whole && args.get("whole").and_then(Value::as_bool).unwrap_or(true), ..rules },
        Some("raid") if rules.body_camera => {
            use sandbox_game::battleground::maps::Map;
            let named = || Map::built().map(|m| m.about().id).collect::<Vec<_>>().join(", ");
            let map = args.get("map").and_then(Value::as_str).map_or(Ok(Map::Foundry), |id| Map::from_id(id).filter(|m| m.about().built).ok_or_else(|| format!("map 은 {} 가운데 하나입니다 ({id} 아님)", named())))?;
            BattleConfig::raid_on(map, 0.0)
        }
        Some("raid") => return Err("mode raid 는 rules field 에서만 합니다".into()),
        Some(other) => return Err(format!("mode 는 zone, raid 가운데 하나입니다 ({other} 아님)")),
    };
    let rules = match args.get("hour").and_then(Value::as_str) {
        None => rules,
        Some(hour) => BattleConfig { dark: match hour { "day" => 0.0, "dusk" => 0.5, "night" => 1.0, other => return Err(format!("hour 는 day, dusk, night 가운데 하나입니다 ({other} 아님)")) }, ..rules },
    };
    Ok(if args.get("bots").is_some() { BattleConfig { bots_play: level_of(args, "bots")?, ..rules } } else { rules })
}

/// 그 규칙의 이름. 답과 기록(`[BATTLE]`)이 같은 이름을 적습니다
fn rules_of(config: &BattleConfig) -> &'static str {
    if config.mode != sandbox_game::battleground::raid::Mode::Zone { "raid" } else if config.body_camera { "field" } else if config.close && config.graded { "official_graded" } else if config.close { "official_close" } else if config.official_screen { "official_screen" } else if config.green { "official_green" } else if config.like { "official_like" } else { "island" }
}

const NOT_HERE: &str = "battleground 프로필이 아닙니다 (world_new 에 profile=battleground 필요)";

pub(crate) struct Match {
    game: Battle,
    player: Survivor,
    /// 같은 편의 다른 놀이꾼들과, 서로 말하는 무전. 혼자면 비어 있습니다
    mates: Vec<Survivor>,
    radio: Radio,
}

impl Match {
    fn new(seed: u64, config: BattleConfig, team: usize) -> Self {
        let mut game = Battle::new(seed, config);
        game.seats_for(team);
        Match { player: Survivor::of(&config), mates: (1..team).map(|_| Survivor::of(&config)).collect(), radio: Radio::new(seed, true), game }
    }
}

/// `team`: 같은 편이 되어 함께 노는 놀이꾼의 수, 1~4
fn team_of(args: &Value) -> Result<usize, String> {
    match args.get("team").map(|t| t.as_u64()) {
        None => Ok(1),
        Some(Some(n)) if (1..=MOST as u64).contains(&n) => Ok(n as usize),
        _ => Err(format!("team 은 1부터 {MOST}까지입니다")),
    }
}

/// 다른 곳(공식 서버의 규칙을 따르는 판)에서 오는 그림과 소리에 답하는 놀이꾼. 이 프로그램의 섬은 모릅니다
pub(crate) struct Guest {
    player: Survivor,
    step: u64,
    /// 어느 눈으로 보는가. 눈은 함께 쓰므로, 사이에 다른 명령이 바꾸었을 수 있습니다
    drawn: Drawn,
}

/// 놀이꾼의 눈과 귀. 판이 바뀌어도 그대로 씁니다
#[derive(Default)]
pub(crate) enum BattleSenses {
    /// 지도와 화면의 글자만 봅니다
    #[default]
    MapOnly,
    /// 첫 판 때 여기서 엽니다
    On(Device),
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
        (self.cfg.profile == GameProfile::Battleground).then(|| Match { player: Survivor::trained(), ..Match::new(self.cfg.seed, BattleConfig::default(), 1) })
    }

    /// `battle_act { chunk: [{keys, buttons, dx, dy, scroll, repeat}] }`: 한 번에 1~300걸음(한 걸음 1/30초). 끝난 뒤의 화면과 그동안의 소리를 돌려줍니다.
    /// 빈 `chunk` 는 걸음 없이 지금 화면만 보여 줍니다. `frame: false` 면 그림을 그리지 않고 소리만 돌려줍니다.
    /// `watch: true` 는 사람이 볼 화면입니다: 규칙이 모자이크를 정했으면(`field`) 머리를 덮어 줍니다. 놀이꾼에게 줄 그림에는 쓰지 않습니다.
    pub fn api_battle_act(&mut self, args: &Value) -> Result<Value, String> {
        let battle = self.battle.as_mut().ok_or(NOT_HERE)?;
        let chunk: Vec<StepInput> = match args.get("chunk") {
            Some(c) => serde_json::from_value(c.clone()).map_err(|e| format!("chunk 를 읽을 수 없습니다: {e}"))?,
            None => Vec::new(),
        };
        let watch = args.get("watch").and_then(Value::as_bool) == Some(true);
        if chunk.is_empty() {
            let game = &battle.game;
            return Ok(shown_json(&Shown { step: game.step, frame: if watch { game.for_people() } else { game.frame() }, audio: Vec::new(), over: game.over() }));
        }
        if args.get("frame").and_then(Value::as_bool) == Some(false) {
            let (step, audio, over) = battle.game.act_unseen(&chunk)?;
            let audio: Vec<u8> = audio.iter().flat_map(|v| v.to_le_bytes()).collect();
            return Ok(json!({"ok": true, "step": step, "over": over, "audio_base64": STANDARD.encode(&audio)}));
        }
        if watch {
            let (step, audio, over) = battle.game.act_unseen(&chunk)?;
            return Ok(shown_json(&Shown { step, frame: battle.game.for_people(), audio, over }));
        }
        battle.game.act(&chunk).map(|shown| shown_json(&shown))
    }

    /// `battle_begin { rules, bots }`: 규칙과 봇을 골라 새 판을 엽니다. 놀이꾼은 `battle_act` 로 밖에서 들어옵니다.
    pub fn api_battle_begin(&mut self, args: &Value) -> Result<Value, String> {
        self.refuse_during_test()?;
        let config = config_of(args)?;
        let seed = args.get("seed").and_then(Value::as_u64).unwrap_or(self.cfg.seed);
        self.battle.as_ref().ok_or(NOT_HERE)?;
        self.battle = Some(Match::new(seed, config, 1));
        Ok(json!({"ok": true, "seed": seed, "bots": config.bots}))
    }

    /// `battle_guest { rules }`: 밖에서 오는 그림과 소리에 답할 놀이꾼을 새로 앉힙니다. 세계는 필요 없습니다.
    pub fn api_battle_guest(&mut self, args: &Value) -> Result<Value, String> {
        self.open_battle_senses();
        let config = config_of(args)?;
        if let BattleSenses::Learned(learned) = &mut self.battle_senses {
            learned.painted(config.drawn());
        }
        self.battle_guest = Some(Guest { player: Survivor::of(&config), step: 0, drawn: config.drawn() });
        let senses = if matches!(self.battle_senses, BattleSenses::Learned(_)) { "learned" } else { "none" };
        Ok(json!({"ok": true, "senses": senses}))
    }

    /// `battle_answer { rgb_base64, audio_base64, gone, step }`: 1024x576 그림 한 장, 지난번 답한 그림 뒤의 소리(32kHz 스테레오 s16le), 그 사이에 흐른 걸음 수, 판의 걸음(없으면 더해 갑니다).
    /// 답은 `chunk` 와 걸린 시간(ms: 눈, 귀, 나머지)입니다.
    pub fn api_battle_answer(&mut self, args: &Value) -> Result<Value, String> {
        let (frame, audio) = seen_and_heard(args)?;
        let gone = args.get("gone").and_then(Value::as_u64).unwrap_or(0);
        let mut numb = Numb;
        let senses: &mut dyn Senses = match &mut self.battle_senses {
            BattleSenses::Learned(learned) => learned.as_mut(),
            _ => &mut numb,
        };
        let guest = self.battle_guest.as_mut().ok_or("battle_guest 를 먼저 부릅니다")?;
        // 앞이 끊겼다 이어진 판에서는 흐른 걸음보다 판의 걸음이 앞섭니다
        senses.painted(guest.drawn);
        guest.step = args.get("step").and_then(Value::as_u64).unwrap_or(guest.step + gone);
        let chunk = guest.player.answer(senses, &frame, &audio, guest.step, gone as usize);
        Ok(json!({"ok": true, "chunk": chunk, "spent_ms": guest.player.spent.last(), "risk": guest.player.risk, "pictures": guest.player.risk.pictures()}))
    }

    /// `battle_sense { rgb_base64, audio_base64, rules? }`: 그림 한 장과 1초까지의 소리에서 놀이꾼이 무엇을 읽고 보고 듣는지만 돌려줍니다. 행동은 없습니다.
    /// 어디서 온 그림인지는 모릅니다. 녹화한 화면을 얼마나 읽는지 재는 데 씁니다.
    pub fn api_battle_sense(&mut self, args: &Value) -> Result<Value, String> {
        let (frame, audio) = seen_and_heard(args)?;
        self.open_battle_senses();
        let mut numb = Numb;
        let senses: &mut dyn Senses = match &mut self.battle_senses {
            BattleSenses::Learned(learned) => learned.as_mut(),
            _ => &mut numb,
        };
        let config = config_of(args)?;
        senses.painted(config.drawn());
        let mut look = senses.look_at_picture(&frame);
        // 옛 눈은 80도 그림으로, official_close 의 눈은 90도 그림으로 배웠습니다. 화각은 rules 로 알려 줍니다
        Survivor::of(&config).as_wide(&mut look);
        let sights: Vec<Value> = look.sights.iter().map(|s| json!({"kind": if s.kind == SightKind::Person { "person" } else { "thing" }, "right_deg": s.right.to_degrees(), "up_deg": s.up.to_degrees()})).collect();
        // 앞뒤는 가만히 있는 머리로 알 수 없어, 가장 그럴듯한 방향 하나만 냅니다
        let noises: Vec<Value> = senses
            .listen_to_piece(&audio)
            .iter()
            .map(|n| {
                let best = (0..WAYS_ROUND).max_by(|a, b| n.chances[*a].total_cmp(&n.chances[*b])).unwrap_or(0);
                json!({"kind": format!("{:?}", n.kind).to_lowercase(), "sure": n.sure, "right_deg": middle_of(best).to_degrees(), "metres": n.metres, "up": n.up})
            })
            .collect();
        Ok(json!({"ok": true, "senses": senses.name(), "signs": read_signs(&frame), "sights": sights, "ways_m": look.ways, "noises": noises}))
    }

    /// 놀이꾼의 눈과 귀. 첫 판 때 열어 둡니다
    fn open_battle_senses(&mut self) {
        if let BattleSenses::On(device) = &self.battle_senses {
            self.battle_senses = match Learned::own(device) {
                Ok(learned) => {
                    eprintln!("[BATTLE SEES] the quick eye inside the program on {}", lv_core::device::device_label(device));
                    BattleSenses::Learned(Box::new(learned))
                }
                Err(e) => {
                    eprintln!("[ISLAND EYES] 배운 눈과 귀를 열지 못해 지도만 봅니다: {e:#}");
                    BattleSenses::MapOnly
                }
            };
        }
    }

    /// `battle_play { steps, trace, told, bots, setting, pace }`: 지금 판을 이어서 스스로 놉니다.
    /// `bots` 는 봇의 난이도입니다(old, low, middle, high, mixed). 아직 시작하지 않은 판에서만 바꿀 수 있습니다.
    /// `trace` 는 느낀 것과 실제로 있던 것을 나란히 적습니다(재기 위한 기록이고, 놀이꾼은 읽지 않습니다).
    /// `told` 는 진단입니다: `["people", "things", "ways", "sounds"]` 가운데 적은 감각을 정답으로 바꿉니다. 점수가 아닙니다.
    /// `team` 은 같은 편으로 함께 노는 놀이꾼의 수(1~4)입니다. 둘부터는 서로의 표시를 보고 무전으로 말합니다.
    /// `setting` 은 `standard`(결정하는 동안 게임이 멈춥니다) 또는 `realtime`(멈추지 않고, 그동안 키가 풀립니다)입니다. `pace { always, eyes, ear }` 는 그 시간(ms)입니다.
    pub fn api_battle_play(&mut self, args: &Value) -> Result<Value, String> {
        self.refuse_during_test()?;
        let steps = args.get("steps").and_then(Value::as_u64).unwrap_or(MOST_STEPS).clamp(1, MOST_STEPS);
        let trace = args.get("trace").and_then(Value::as_bool).unwrap_or(false);
        let (told, mut config, pace) = (told_of(args)?, config_of(args)?, pace_of(args)?);
        // 기다리지 않는 공식 판의 그림은 동영상으로 옵니다.
        config.streamed = config.like && pace.is_some();
        let level = config.bots_play;
        // 탈출하는 놀이꾼은 아직 정답을 듣습니다. 제 눈과 귀로 노는 것처럼 내놓지 않습니다
        let raids = config.mode != sandbox_game::battleground::raid::Mode::Zone;
        if raids && !(told.people && told.things && told.ways && told.sounds) {
            return Err("mode raid 를 스스로 노는 놀이꾼은 아직 제 눈과 귀로 놀지 못합니다. told 에 people, things, ways, sounds 를 모두 적으면 진단으로 놉니다. battle_begin 과 battle_act 로는 누구나 놀 수 있습니다".into());
        }
        let team = team_of(args)?;
        if team > 1 && (raids || pace.is_some()) {
            return Err("팀은 아직 mode zone, setting standard 에서만 놉니다".into());
        }
        let seed = self.cfg.seed;
        let battle = self.battle.as_mut().ok_or(NOT_HERE)?;
        if config != battle.game.config || args.get("team").is_some() && team != battle.game.players() {
            if battle.game.step > 0 {
                return Err("이미 시작한 판의 봇은 바꿀 수 없습니다 (world_new 로 새로 시작)".into());
            }
            *battle = Match::new(seed, config, team);
        }
        self.open_battle_senses();
        let mut numb = Numb;
        let senses: &mut dyn Senses = match &mut self.battle_senses {
            BattleSenses::Learned(learned) => learned.as_mut(),
            _ => &mut numb,
        };
        let Match { game, player, mates, radio } = self.battle.as_mut().ok_or(NOT_HERE)?;
        let until = game.step + steps;
        if raids {
            let (mut runner, mut acts) = (sandbox_game::battleground::raid_player::Runner::default(), 0);
            while !game.over() && game.step < until {
                let act = runner.act(game);
                game.act_unseen(&act)?;
                acts += 1;
            }
            let truth = game.raid_truth();
            eprintln!("[BATTLE RAID] step {}, {acts} acts, {truth:?}, told", game.step);
            return Ok(json!({"ok": true, "senses": "none", "told": true, "acts": acts, "over": game.over(), "result": truth, "rules": rules_of(&config), "bots": level}));
        }
        (player.pace, player.thinks) = (pace, 0);
        player.spent.clear();
        let acts = if mates.is_empty() {
            play_on(game, player, senses, until, told, trace)?
        } else {
            let first = std::mem::replace(player, Survivor::trained());
            let mut all: Vec<Survivor> = std::iter::once(first).chain(mates.drain(..)).collect();
            let acts = play_together(game, &mut all, senses, radio, until, told, trace);
            *player = all.remove(0);
            *mates = all;
            game.sits(0);
            acts?
        };
        // 팀이면 한 사람씩: 얼마나 살았고 누구를 쓰러뜨렸나
        let each: Vec<Value> = if mates.is_empty() { Vec::new() } else { (0..game.players()).map(|k| { game.sits(k); json!(game.truth()) }).collect() };
        if !each.is_empty() {
            game.sits(0);
        }
        let (truth, runs) = (game.truth(), player.looks.runs);
        eprintln!(
            "[BATTLE] {} senses, step {}, {acts} acts, runs {}/{}, place {}, {} kills, {} points, {level:?} bots{}{}{}",
            senses.name(), game.step, runs.0, runs.1, truth.place, truth.kills, truth.points, if told.any() { ", told" } else { "" }, if pace.is_some() { ", realtime" } else { "" }, match rules_of(&config) { "island" => String::new(), name => format!(", {}", name.replace('_', "-")) }
        );
        let rules = player.rules_used();
        if !rules.is_empty() {
            eprintln!("{rules}");
        }
        eprintln!("[BATTLE TIME] {}{}", say_spent(&player.spent), pace.map(|p| format!("; played with always {}, eyes {}, ear {} ms", p.always, p.eyes, p.ear)).unwrap_or_default());
        Ok(json!({"ok": true, "senses": senses.name(), "bots": level, "told": told.any(), "acts": acts, "over": game.over(), "team": each, "result": truth, "looks": player.looks, "rules": rules_of(&config), "risks": player.risks, "setting": if pace.is_some() { "realtime" } else { "standard" }, "pace": pace}))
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
        let end = drills::run(drill, seed, level, &mut Survivor::trained(), senses, told, args.get("trace").and_then(Value::as_bool).unwrap_or(false))?;
        eprintln!("[BATTLE DRILL] {} senses, {} {level:?} {seed}: {}, {}{}", senses.name(), drill.id(), if end.passed { "passed" } else { "failed" }, end.how, if told.any() { ", told" } else { "" });
        Ok(json!({"ok": true, "senses": senses.name(), "told": told.any(), "end": end}))
    }

    /// `battle_curve { rules, bots, seed, times, at }`: 놀이꾼 없이 봇끼리 두면 `at`(초)마다 몇 명이 남는가. 섬이 흉내 내는 경기와 닮았는지 재는 데 씁니다.
    pub fn api_battle_curve(&mut self, args: &Value) -> Result<Value, String> {
        self.refuse_during_test()?;
        let config = config_of(args)?;
        let number = |name: &str| args.get(name).and_then(Value::as_u64);
        let at: Vec<u32> = args.get("at").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).map(|s| s.min(2400) as u32).collect()).unwrap_or_else(|| vec![60, 180, 300, 600, 840, 1200]);
        let (seed, times) = (number("seed").ok_or("seed 가 필요합니다")?, number("times").unwrap_or(1).clamp(1, 32));
        let left: Vec<Vec<u32>> = (seed..seed + times).map(|seed| Battle::left_after(seed, config, &at)).collect();
        eprintln!("[BATTLE CURVE] {:?} bots at {at:?} s: {left:?}", config.bots_play);
        Ok(json!({"ok": true, "at": at, "left": left}))
    }

    /// 재기 위한 정답. 놀이꾼의 길에서는 읽지 않습니다.
    pub fn api_battle_truth(&self) -> Result<Value, String> {
        let battle = self.battle.as_ref().ok_or(NOT_HERE)?;
        let mut truth = serde_json::to_value(battle.game.truth()).map_err(|e| e.to_string())?;
        if let (Some(raid), Some(all)) = (battle.game.raid_truth().filter(|_| battle.game.config.mode != sandbox_game::battleground::raid::Mode::Zone), truth.as_object_mut()) {
            all.insert("raid".into(), json!(raid));
        }
        Ok(truth)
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
    fn a_match_is_named_by_the_rules_it_was_asked_for() {
        for name in ["island", "official_like", "official_screen", "official_green", "official_close", "official_graded", "field"] {
            assert_eq!(rules_of(&config_of(&json!({"rules": name})).unwrap()), name);
        }
    }

    #[test]
    fn both_kinds_of_match_are_chosen_by_name_and_are_one_game() {
        let of = |args: Value| config_of(&args).unwrap();
        let (zone, raid) = (of(json!({"rules": "field", "mode": "zone", "whole": true, "hour": "night"})), of(json!({"rules": "field", "mode": "raid", "hour": "night"})));
        assert!(zone.whole && raid.whole && zone.body_camera && raid.body_camera && zone.drones && raid.drones && zone.dark == 1.0 && raid.dark == 1.0);
        assert!(config_of(&json!({"rules": "official_like", "mode": "raid"})).is_err() && config_of(&json!({"rules": "field", "mode": "dance"})).is_err() && config_of(&json!({"rules": "field", "mode": "raid", "map": "nowhere"})).is_err() && of(json!({"rules": "field", "mode": "raid", "map": "foundry"})).size_m == 128.0 && config_of(&json!({"hour": "noon"})).is_err());
        assert!(!of(json!({"rules": "official_close", "whole": true})).whole, "the published rules take none of it");
        // Somebody from outside begins a raid, looks about and takes a step.
        let mut rt = runtime("battleground");
        rt.api_call("battle_begin", &json!({"rules": "field", "mode": "raid", "seed": 4})).unwrap();
        let shown = rt.api_call("battle_act", &json!({"chunk": [{"keys": ["w"], "repeat": 15}]})).unwrap();
        assert_eq!((shown["step"].as_u64(), shown["over"].as_bool()), (Some(15), Some(false)));
        assert!(rt.api_call("battle_truth", &json!({})).unwrap()["raid"]["s"].is_number());
        // Its own player does not pretend to have eyes for it.
        let mut rt = runtime("battleground");
        assert!(rt.api_call("battle_play", &json!({"rules": "field", "mode": "raid"})).unwrap_err().contains("told"));
        let played = rt.api_call("battle_play", &json!({"rules": "field", "mode": "raid", "told": ["people", "things", "ways", "sounds"]})).unwrap();
        assert!(played["told"] == true && played["over"] == true && played["rules"] == "raid" && !played["result"]["end"].is_null(), "{played}");
    }

    #[test]
    fn two_play_on_one_side_and_go_on_where_they_were() {
        let mut rt = runtime("battleground");
        let ask = |steps: u64| json!({"rules": "field", "whole": true, "team": 2, "steps": steps, "told": ["people", "things", "ways", "sounds"]});
        let first = rt.api_call("battle_play", &ask(900)).unwrap();
        assert!(first["team"].as_array().is_some_and(|t| t.len() == 2) && first["over"] == false, "{first}");
        let then = rt.api_call("battle_play", &ask(300)).unwrap();
        assert!(then["team"][1]["step"].as_u64() > first["team"][1]["step"].as_u64(), "{then}");
        assert!(rt.api_call("battle_play", &json!({"team": 9})).is_err() && rt.api_call("battle_play", &json!({"rules": "field", "mode": "raid", "team": 2, "told": ["people", "things", "ways", "sounds"]})).is_err());
        let alone = runtime("battleground").api_call("battle_play", &json!({"steps": 60})).unwrap();
        assert_eq!(alone["team"].as_array().map(Vec::len), Some(0));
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
    fn a_game_that_does_not_wait_goes_on_while_the_player_thinks() {
        let play = |args: Value| runtime("battleground").api_call("battle_play", &args);
        let (waits, goes_on) = (play(json!({"steps": 900})).unwrap(), play(json!({"steps": 900, "setting": "realtime", "pace": {"always": 200, "eyes": 0, "ear": 0}})).unwrap());
        assert_eq!((waits["setting"].as_str(), goes_on["setting"].as_str()), (Some("standard"), Some("realtime")));
        assert!(goes_on["acts"].as_u64() < waits["acts"].as_u64(), "{goes_on} {waits}");
        assert!(play(json!({"pace": {"always": 1, "eyes": 1, "ear": 1}})).is_err() && play(json!({"setting": "slow"})).is_err());
    }

    #[test]
    fn a_match_like_the_official_one_begins_in_a_plane_and_says_when_it_came_down() {
        let mut rt = runtime("battleground");
        let played = rt.api_call("battle_play", &json!({"rules": "official_like", "steps": 4500})).unwrap();
        assert_eq!((played["rules"].as_str(), played["bots"].as_str()), (Some("official_like"), Some("high")));
        assert!(played["result"]["landed_s"].as_f64().is_some_and(|s| s < 150.0), "{played}");
        let curve = rt.api_call("battle_curve", &json!({"rules": "official_like", "seed": 5, "at": [30, 60]})).unwrap();
        assert!(curve["left"][0][1].as_u64() <= curve["left"][0][0].as_u64());
        assert!(rt.api_call("battle_play", &json!({"rules": "moon"})).is_err());
    }

    #[test]
    fn a_guest_answers_pictures_and_sound_alone_as_it_does_on_the_island() {
        // The same match twice: played here, and by a guest that gets nothing but what comes over the wire.
        let mut here = runtime("battleground");
        here.api_call("battle_play", &json!({"steps": 1500})).unwrap();
        let there = here.api_call("battle_truth", &json!({})).unwrap();
        let (mut world, mut guest) = (runtime("battleground"), runtime("battleground"));
        guest.api_call("battle_guest", &json!({})).unwrap();
        let mut shown = world.api_call("battle_act", &json!({})).unwrap();
        let mut before = 0;
        while shown["step"].as_u64() < Some(1500) && shown["over"] == false {
            let step = shown["step"].as_u64().unwrap();
            let said = guest.api_call("battle_answer", &json!({"rgb_base64": shown["rgb_base64"], "audio_base64": shown["audio_base64"], "gone": step - before, "step": step})).unwrap();
            before = step;
            shown = world.api_call("battle_act", &json!({"chunk": said["chunk"]})).unwrap();
        }
        let truth = world.api_call("battle_truth", &json!({})).unwrap();
        assert_eq!((&truth["walked_m"], &truth["step"], &truth["shots"]), (&there["walked_m"], &there["step"], &there["shots"]));
        let quiet = world.api_call("battle_act", &json!({"chunk": [{"repeat": 1}], "frame": false})).unwrap();
        assert!(quiet.get("rgb_base64").is_none() && quiet["audio_base64"].is_string());
        assert!(guest.api_call("battle_answer", &json!({"rgb_base64": "AAAA"})).is_err());
        // What is read off a picture alone, by somebody who has no island.
        let now = world.api_call("battle_act", &json!({})).unwrap();
        let read = guest.api_call("battle_sense", &json!({"rgb_base64": now["rgb_base64"]})).unwrap();
        let truth = world.api_call("battle_truth", &json!({})).unwrap();
        assert!((read["signs"]["health"].as_f64().unwrap() - truth["health"].as_f64().unwrap()).abs() < 1.5 && read["signs"]["heading"].is_number() && read.get("chunk").is_none());
        assert!(world.api_call("battle_begin", &json!({"rules": "official_like", "seed": 9})).is_ok());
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

    #[test]
    fn who_watches_gets_heads_under_a_mosaic_and_the_player_does_not() {
        let mut rt = runtime("battleground");
        let mut game = Battle::new(984_905, BattleConfig { size_m: 400.0, bots: 1, like: false, ..BattleConfig::field() });
        game.loot.clear();
        let at = (0..3000u32).map(|n| (60.0 + (n % 56) as f32 * 5.0, 60.0 + (n / 56) as f32 * 5.0)).find(|(x, z)| game.land.height(*x, *z) > 0.8 && game.free(*x, *z) && game.free(*x, *z + 2.5)).unwrap();
        game.set_down(at.0, at.1, 0.0);
        let y = game.land.surface(at.0, at.1 + 2.5);
        let him = &mut game.fighters[1];
        (him.x, him.y, him.z, him.yaw, him.alive, him.armed, him.helmet) = (at.0, y, at.1 + 2.5, std::f32::consts::PI, true, false, false);
        rt.battle.as_mut().unwrap().game = game;
        let mut picture = |args: Value| rt.api_call("battle_act", &args).unwrap()["rgb_base64"].as_str().unwrap().to_string();
        let (eye, watched) = (picture(json!({})), picture(json!({"watch": true})));
        assert!(eye != watched && eye.len() == watched.len());
        assert!(eye == picture(json!({"watch": false})), "the player's picture is the one without");
        assert!(!picture(json!({"chunk": [{"repeat": 1}], "watch": true})).is_empty());
    }
}
