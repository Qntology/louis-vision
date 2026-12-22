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

## Commands (sandbox-runtime)

| command | what |
| :--- | :--- |
| `game_action` | apply one `GameAction` JSON → `{ok, events, observation}` |
| `game_snapshot` | `GameObservation` — agent-visible: player, inventory, blocks within 8 m. **No oracle fields.** |
| `game_oracle_snapshot` | `GameOracleSnapshot` — scoring only: full blocks, milestones, events, sha256 `state_hash` |
| `sim_step` | advances world + game clock; response has a compact `game` summary (null in default) |

`game_action` examples:

```json
{"type":"move_to","x":12.5,"z":8.5}
{"type":"mine_block","x":12,"z":8}
{"type":"craft","recipe":"planks"}
{"type":"place_block","x":12,"z":9,"block":"crafting_table"}
{"type":"equip","item":"wooden_pickaxe"}
{"type":"smelt","count":1}
{"type":"command","command":"/give @s diamond_pickaxe"}
{"type":"set_game_mode","mode":"creative"}
```

Errors are typed strings from `GameError` (e.g. `wrong_tool`, `out_of_reach`,
`missing_station`, `missing_ingredients`, `no_furnace`, `missing_fuel`).

## Rules in this cut

- Blocks 12 · items 15 · recipes 7 · tools: wooden pickaxe (tier 1, 59), stone pickaxe (tier 2, 131).
- Mining tier: stone / coal_ore ≥ 1, iron_ore ≥ 2, obsidian ≥ 3 (no tier-3 tool yet).
- Smelting: 1 iron_ore + 1 coal in a placed furnace → iron_ingot after 100 ticks (10 s).
- `Command` and non-survival `SetGameMode` are audited (`allowed:false`) and change nothing.
- Deterministic: same seed + same actions → identical events, oracle snapshot and sha256 hash.
- Ordered 13-rung public CUA-bench ladder; **only rungs 0..7 are executable predicates**:

  `log → crafting_table → wooden_pickaxe → cobblestone → stone_pickaxe → furnace → iron_ore → iron_ingot`

  Rungs 8..12 (`kill_hostile_mob`, `flint_and_steel`, `obsidian`, `portal`, `enter_nether`)
  are reported `supported:false`, `reached:false` and never pay.
  `score_pct = reached_count / 13 * 100` (8/13 = 61.538…).
- This is our own lightweight simulator, not Minecraft; no Minecraft assets/data.

## Tests

```powershell
cd apps/vision
cargo test --offline -p sandbox-game
cargo test --offline -p sandbox-runtime --test minecraft_like_profile
cargo run --offline -p sandbox-game --example ladder_baseline -- --seed 20261222
```

- `sandbox-game`: 39 tests (registry, rules, deterministic replay, milestone ordering,
  observation/oracle split, default-profile isolation).
- `sandbox-runtime` `tests/minecraft_like_profile.rs`: 6 tests through `api_call`
  (opt-in profile, ladder replay via `game_action` + `sim_step(100)`, oracle hash verify,
  switching profile back leaves the default world snapshot + `traj_digests` bit-identical).

## Limits

- No combat / flint-and-steel use / obsidian / portal / Nether (rungs 9..13).
- CPU raycaster does not draw the block overlay yet; no vision_only agent.
- Movement checks only the destination column (no collision/height); actions are atomic.
- No UI profile selector yet (API only).
- A local result is **not** an official CUA-bench Game score.
