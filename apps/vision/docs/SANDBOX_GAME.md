# sandbox-game — `minecraft_like` Sim Sandbox profile (2026-12-22)

`crates/sandbox-game` is an isolated, deterministic game-rule layer over `sandbox-world`.
Its first profile is **`minecraft_like`** (2.5D block columns on the sandbox terrain:
one logical block = 2×2 terrain cells = 1 m). The default profile is untouched.

## Enable

```jsonc
// api_call("world_new", ...)
{"seed": 20261222, "size": 64, "profile": "minecraft_like"}
```

- `RuntimeConfig.profile = GameProfile::MinecraftLike` also selects it at construction.
- `profile` omitted = keep the current profile; `"default"` removes the game state again.
- `world_new` 응답은 기존과 같은 world snapshot이고, 게임 상태는 아래 명령으로 읽는다.
- UI: 🌍 월드 설정의 **프로파일** select (`default` / `minecraft_like`). 월드 재생성 때 적용된다.
  (Tauri `world_new` 명령과 dev-server `api_call` 모두 `profile` 인자를 받는다.)

## Commands (sandbox-runtime)

| command | what |
| :--- | :--- |
| `game_action` | apply one `GameAction` JSON → `{ok, events, observation}` |
| `game_play` | the player plays on by itself → `{eyes, milestones_reached, ladder_len, next, score_pct, truth_reads, agent}` (see below) |
| `game_snapshot` | `GameObservation` — agent-visible: player, inventory, blocks/mobs within 8 m. **No oracle fields.** |
| `game_oracle_snapshot` | `GameOracleSnapshot` — scoring only: full blocks, mobs, milestones, events, sha256 `state_hash` |
| `game_frame` | deterministic top-down RGB tile frame of the **observation only** (`{width,height,format:"rgb8",tile_px,rgb_base64}`) |
| `sim_step` | advances world + game clock (1 tick = 0.1 s); response has a compact `game` summary (null in default) |

`game_action` examples:

```json
{"type":"move_to","x":12.5,"z":8.5}
{"type":"mine_block","x":12,"z":8}
{"type":"craft","recipe":"planks"}
{"type":"place_block","x":12,"z":9,"block":"crafting_table"}
{"type":"equip","item":"wooden_pickaxe"}
{"type":"smelt","count":1}
{"type":"attack","mob":0}
{"type":"use_on","item":"flint_and_steel","x":16,"z":16}
{"type":"enter_portal"}
{"type":"command","command":"/give @s diamond_pickaxe"}
{"type":"set_game_mode","mode":"creative"}
```

Errors are typed strings from `GameError` (e.g. `wrong_tool`, `out_of_reach`,
`missing_station`, `missing_ingredients`, `no_furnace`, `missing_fuel`,
`unknown_mob`, `not_portal_frame`, `no_portal_nearby`).

## Playing by itself

`game_play { ticks }` hands the running game to the player (`src/observer.rs`) for `ticks` tenths of a second (default 6000,
at most 36000). It walks, digs, builds, fights and flees with what it sees in first person, and never asks the world:
`truth_reads` in the answer is 0. A second call goes on with the same game. On the screen it is the button
**🎮 스스로 놀기** below the profile select, shown while the world is a `minecraft_like` one.

It sees with one of two pairs of eyes, and says which:

- `learned`: the front layers of EmbeddingGemma 2 and the column reader, which is part of the program (7.9 MB, taught on
  pictures of this simulator only). A `column_reader.safetensors` in the folder of the distilled heads is used instead of it.
  Reading a picture takes game time.
- `rules`: the colour rules inside `sandbox-game`, when EmbeddingGemma 2 is not there or there is no graphics card: on the
  processor one look would take too much game time. Only a reader of your own in that folder is used on the processor too.

What it has set up itself (crafting table, furnace) it knows without looking: a furnace is made of stone and is easily
read as one. The ground it walks on rises and falls like the terrain of the world, one block for a metre; a step is never
higher than one block, so every slope can be walked. The rules of the game do not change with the height. The colour
rules expect flat ground, so on a rugged world the learned eyes are the ones to use.

## Rules in this cut

- Blocks 14 · items 16 · recipes 8 · tools: wooden pickaxe (tier 1, 59), stone pickaxe
  (tier 2, 131), iron pickaxe (tier 3, 250).
- Mining tier: stone / coal_ore ≥ 1, iron_ore ≥ 2, obsidian ≥ 3.
- Gravel drops flint; 1 iron_ingot + 1 flint → flint_and_steel; 3 iron_ingot + 2 stick
  → iron_pickaxe (needs a placed crafting table).
- Smelting: 1 iron_ore + 1 coal in a placed furnace → iron_ingot after 100 ticks (10 s).
- Hostile mobs: deterministic worldgen placement (2..8, one per 256 columns), 4 hp.
  `attack` deals `1 + pickaxe tier` damage within reach (a stone pickaxe kills in 2 hits).
- Portal: an empty centre surrounded by 8 obsidian (3×3 ring) + `use_on flint_and_steel`
  lights a `portal` block; `enter_portal` within reach sets `entered_nether`.
- `Command` and non-survival `SetGameMode` are audited (`allowed:false`) and change nothing.
- Deterministic: same seed + same actions → identical events, oracle snapshot and sha256 hash.
- **All 13 public CUA-bench rungs are executable predicates**:

  `log → crafting_table → wooden_pickaxe → cobblestone → stone_pickaxe → furnace →
  iron_ore → iron_ingot → kill_hostile_mob → flint_and_steel → obsidian → portal → enter_nether`

  `score_pct = reached_count / 13 * 100` (13/13 = 100).
- This is our own lightweight simulator, not Minecraft; no Minecraft assets/data.

## Observation frame (first pixel surface)

`src/render.rs` — `render_observation(&GameObservation) -> GameFrame` draws a top-down
tile frame (8 px per block, 17×17 blocks around the player, 136×136 px) from
`visible_blocks` / `visible_mobs` / `player` **only** (no oracle state).
`block_rgb(block)` / `block_for_rgb(rgb)` / `decode_blocks(frame, ...)` round-trip block
tiles. `GameState::observation_frame()` and the `game_frame` command expose it.
The player of `game_play` does not use this frame. It gets first-person pictures from two eyes (`src/fps.rs`).

## Tests

```powershell
cd apps/vision
cargo test --offline -p sandbox-game
cargo test --offline -p sandbox-runtime --test minecraft_like_profile
cargo test --offline -p sandbox-runtime --lib -- play::
cargo run --offline -p sandbox-game --example ladder_baseline -- --seed 20261222
```

- `sandbox-game`: 87 tests (registry, rules incl. attack/portal, deterministic replay,
  milestone ordering, observation/oracle split, default-profile isolation, render frame,
  first-person pictures, columns, moving things, the player and what it remembers).
- `sandbox-runtime` `src/play.rs`: 5 tests of the player behind `game_play`.
- `sandbox-runtime` `tests/minecraft_like_profile.rs`: 7 tests through `api_call`
  (opt-in profile, full 13-rung ladder replay via `game_action` + `sim_step` waits,
  oracle hash verify, `game_frame`, switching profile back leaves the default world
  snapshot + `traj_digests` bit-identical).

## Limits

- `game_frame` is top-down; the first-person pictures of the player are not shown on the screen yet.
- Movement checks only the destination column (no collision/height); actions are atomic.
- No official CUA-bench Game trial (real Minecraft + native grader); local results are
  not an official score.
