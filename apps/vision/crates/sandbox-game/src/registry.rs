//! Block, item, tool, recipe and milestone registry for the `minecraft_like` profile.
//!
//! The names and numbers are our own lightweight rules, not extracted Minecraft data.
//! Nothing here is a copy of Minecraft assets: blocks are coloured primitives and the
//! registry only models the first eight rungs of the public 13-rung milestone ladder.

use serde::{Deserialize, Serialize};

/// Number of rungs in the public CUA-bench Game Minecraft ladder.
pub const LADDER_LEN: usize = 13;

/// Rungs with an executable predicate. All 13 rungs of the public ladder are
/// modelled: the first eight by gathering/crafting/smelting, rungs 9..13 by a
/// hostile-mob attack, flint and steel, obsidian, a 3x3 obsidian portal frame
/// and entering the Nether.
pub const SUPPORTED_RUNG_COUNT: usize = 13;

/// Reach (m) for mining, placing and using a station. One logical block is 1 m.
pub const REACH_M: f32 = 4.5;

/// Smelting one iron ore takes 100 ticks (10 s at the 0.1 s world tick).
pub const SMELT_TICKS: u64 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockId {
    Grass,
    Dirt,
    Stone,
    Cobblestone,
    Log,
    Planks,
    CraftingTable,
    Furnace,
    CoalOre,
    IronOre,
    Obsidian,
    Bedrock,
    Gravel,
    Portal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockSpec {
    pub block: BlockId,
    pub id: &'static str,
    pub label: &'static str,
    /// Mining time at hand speed in ticks (0.1 s each). Informational in this cut:
    /// actions are atomic and the tick clock is advanced by the harness.
    pub hardness_ticks: u32,
    /// Minimum pickaxe tier needed to get a drop. 0 = any hand works.
    pub required_tier: u8,
    pub drop_item: Option<ItemId>,
    pub drop_count: u32,
    pub breakable: bool,
    /// The item that places this block, if any.
    pub places_item: Option<ItemId>,
}

impl BlockId {
    pub const ALL: [BlockId; 14] = [
        BlockId::Grass,
        BlockId::Dirt,
        BlockId::Stone,
        BlockId::Cobblestone,
        BlockId::Log,
        BlockId::Planks,
        BlockId::CraftingTable,
        BlockId::Furnace,
        BlockId::CoalOre,
        BlockId::IronOre,
        BlockId::Obsidian,
        BlockId::Bedrock,
        BlockId::Gravel,
        BlockId::Portal,
    ];

    pub fn spec(self) -> BlockSpec {
        match self {
            BlockId::Grass => BlockSpec { block: self, id: "grass", label: "grass block", hardness_ticks: 6, required_tier: 0, drop_item: Some(ItemId::Dirt), drop_count: 1, breakable: true, places_item: None },
            BlockId::Dirt => BlockSpec { block: self, id: "dirt", label: "dirt", hardness_ticks: 6, required_tier: 0, drop_item: Some(ItemId::Dirt), drop_count: 1, breakable: true, places_item: Some(ItemId::Dirt) },
            BlockId::Stone => BlockSpec { block: self, id: "stone", label: "stone", hardness_ticks: 20, required_tier: 1, drop_item: Some(ItemId::Cobblestone), drop_count: 1, breakable: true, places_item: None },
            BlockId::Cobblestone => BlockSpec { block: self, id: "cobblestone", label: "cobblestone", hardness_ticks: 20, required_tier: 1, drop_item: Some(ItemId::Cobblestone), drop_count: 1, breakable: true, places_item: Some(ItemId::Cobblestone) },
            BlockId::Log => BlockSpec { block: self, id: "log", label: "log", hardness_ticks: 15, required_tier: 0, drop_item: Some(ItemId::Log), drop_count: 1, breakable: true, places_item: Some(ItemId::Log) },
            BlockId::Planks => BlockSpec { block: self, id: "planks", label: "planks", hardness_ticks: 15, required_tier: 0, drop_item: Some(ItemId::Planks), drop_count: 1, breakable: true, places_item: Some(ItemId::Planks) },
            BlockId::CraftingTable => BlockSpec { block: self, id: "crafting_table", label: "crafting table", hardness_ticks: 15, required_tier: 0, drop_item: Some(ItemId::CraftingTable), drop_count: 1, breakable: true, places_item: Some(ItemId::CraftingTable) },
            BlockId::Furnace => BlockSpec { block: self, id: "furnace", label: "furnace", hardness_ticks: 20, required_tier: 1, drop_item: Some(ItemId::Furnace), drop_count: 1, breakable: true, places_item: Some(ItemId::Furnace) },
            BlockId::CoalOre => BlockSpec { block: self, id: "coal_ore", label: "coal ore", hardness_ticks: 30, required_tier: 1, drop_item: Some(ItemId::Coal), drop_count: 1, breakable: true, places_item: None },
            BlockId::IronOre => BlockSpec { block: self, id: "iron_ore", label: "iron ore", hardness_ticks: 40, required_tier: 2, drop_item: Some(ItemId::IronOre), drop_count: 1, breakable: true, places_item: None },
            BlockId::Obsidian => BlockSpec { block: self, id: "obsidian", label: "obsidian", hardness_ticks: 80, required_tier: 3, drop_item: Some(ItemId::Obsidian), drop_count: 1, breakable: true, places_item: Some(ItemId::Obsidian) },
            BlockId::Bedrock => BlockSpec { block: self, id: "bedrock", label: "bedrock", hardness_ticks: 0, required_tier: 0, drop_item: None, drop_count: 0, breakable: false, places_item: None },
            BlockId::Gravel => BlockSpec { block: self, id: "gravel", label: "gravel", hardness_ticks: 10, required_tier: 0, drop_item: Some(ItemId::Flint), drop_count: 1, breakable: true, places_item: None },
            BlockId::Portal => BlockSpec { block: self, id: "portal", label: "nether portal", hardness_ticks: 0, required_tier: 0, drop_item: None, drop_count: 0, breakable: false, places_item: None },
        }
    }

    pub fn id(self) -> &'static str {
        self.spec().id
    }

    pub fn from_id(id: &str) -> Option<BlockId> {
        BlockId::ALL.into_iter().find(|b| b.id() == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemId {
    Log,
    Planks,
    Stick,
    CraftingTable,
    WoodenPickaxe,
    Cobblestone,
    StonePickaxe,
    Furnace,
    Coal,
    IronOre,
    IronIngot,
    Flint,
    FlintAndSteel,
    Obsidian,
    Dirt,
    IronPickaxe,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolSpec {
    /// Pickaxe tier: 1 wood, 2 stone, 3 iron (no tier-3 tool exists in this cut).
    pub tier: u8,
    /// Mining speed multiplier (informational here).
    pub speed: f32,
    /// Blocks this tool can mine before it breaks.
    pub durability: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemSpec {
    pub item: ItemId,
    pub id: &'static str,
    pub label: &'static str,
    /// Block this item places, if any.
    pub places: Option<BlockId>,
    pub tool: Option<ToolSpec>,
}

impl ItemId {
    pub const ALL: [ItemId; 16] = [
        ItemId::Log,
        ItemId::Planks,
        ItemId::Stick,
        ItemId::CraftingTable,
        ItemId::WoodenPickaxe,
        ItemId::Cobblestone,
        ItemId::StonePickaxe,
        ItemId::Furnace,
        ItemId::Coal,
        ItemId::IronOre,
        ItemId::IronIngot,
        ItemId::Flint,
        ItemId::FlintAndSteel,
        ItemId::Obsidian,
        ItemId::Dirt,
        ItemId::IronPickaxe,
    ];

    pub fn spec(self) -> ItemSpec {
        match self {
            ItemId::Log => ItemSpec { item: self, id: "log", label: "log", places: Some(BlockId::Log), tool: None },
            ItemId::Planks => ItemSpec { item: self, id: "planks", label: "planks", places: Some(BlockId::Planks), tool: None },
            ItemId::Stick => ItemSpec { item: self, id: "stick", label: "stick", places: None, tool: None },
            ItemId::CraftingTable => ItemSpec { item: self, id: "crafting_table", label: "crafting table", places: Some(BlockId::CraftingTable), tool: None },
            ItemId::WoodenPickaxe => ItemSpec { item: self, id: "wooden_pickaxe", label: "wooden pickaxe", places: None, tool: Some(ToolSpec { tier: 1, speed: 2.0, durability: 59 }) },
            ItemId::Cobblestone => ItemSpec { item: self, id: "cobblestone", label: "cobblestone", places: Some(BlockId::Cobblestone), tool: None },
            ItemId::StonePickaxe => ItemSpec { item: self, id: "stone_pickaxe", label: "stone pickaxe", places: None, tool: Some(ToolSpec { tier: 2, speed: 4.0, durability: 131 }) },
            ItemId::Furnace => ItemSpec { item: self, id: "furnace", label: "furnace", places: Some(BlockId::Furnace), tool: None },
            ItemId::Coal => ItemSpec { item: self, id: "coal", label: "coal", places: None, tool: None },
            ItemId::IronOre => ItemSpec { item: self, id: "iron_ore", label: "raw iron ore", places: None, tool: None },
            ItemId::IronIngot => ItemSpec { item: self, id: "iron_ingot", label: "iron ingot", places: None, tool: None },
            ItemId::Flint => ItemSpec { item: self, id: "flint", label: "flint", places: None, tool: None },
            ItemId::FlintAndSteel => ItemSpec { item: self, id: "flint_and_steel", label: "flint and steel", places: None, tool: None },
            ItemId::Obsidian => ItemSpec { item: self, id: "obsidian", label: "obsidian", places: Some(BlockId::Obsidian), tool: None },
            ItemId::Dirt => ItemSpec { item: self, id: "dirt", label: "dirt", places: Some(BlockId::Dirt), tool: None },
            ItemId::IronPickaxe => ItemSpec { item: self, id: "iron_pickaxe", label: "iron pickaxe", places: None, tool: Some(ToolSpec { tier: 3, speed: 6.0, durability: 250 }) },
        }
    }

    pub fn id(self) -> &'static str {
        self.spec().id
    }

    pub fn from_id(id: &str) -> Option<ItemId> {
        ItemId::ALL.into_iter().find(|i| i.id() == id)
    }

    pub fn tool(self) -> Option<ToolSpec> {
        self.spec().tool
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Station {
    /// Anywhere (the 2x2 player grid in the reference game).
    Hand,
    /// Needs a placed crafting table within reach.
    CraftingTable,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecipeSpec {
    pub id: &'static str,
    pub output: ItemId,
    pub output_count: u32,
    pub inputs: &'static [(ItemId, u32)],
    pub station: Station,
}

pub const RECIPES: [RecipeSpec; 8] = [
    RecipeSpec { id: "planks", output: ItemId::Planks, output_count: 4, inputs: &[(ItemId::Log, 1)], station: Station::Hand },
    RecipeSpec { id: "sticks", output: ItemId::Stick, output_count: 4, inputs: &[(ItemId::Planks, 2)], station: Station::Hand },
    RecipeSpec { id: "crafting_table", output: ItemId::CraftingTable, output_count: 1, inputs: &[(ItemId::Planks, 4)], station: Station::Hand },
    RecipeSpec { id: "wooden_pickaxe", output: ItemId::WoodenPickaxe, output_count: 1, inputs: &[(ItemId::Planks, 3), (ItemId::Stick, 2)], station: Station::CraftingTable },
    RecipeSpec { id: "stone_pickaxe", output: ItemId::StonePickaxe, output_count: 1, inputs: &[(ItemId::Cobblestone, 3), (ItemId::Stick, 2)], station: Station::CraftingTable },
    RecipeSpec { id: "furnace", output: ItemId::Furnace, output_count: 1, inputs: &[(ItemId::Cobblestone, 8)], station: Station::CraftingTable },
    RecipeSpec { id: "flint_and_steel", output: ItemId::FlintAndSteel, output_count: 1, inputs: &[(ItemId::IronIngot, 1), (ItemId::Flint, 1)], station: Station::Hand },
    RecipeSpec { id: "iron_pickaxe", output: ItemId::IronPickaxe, output_count: 1, inputs: &[(ItemId::IronIngot, 3), (ItemId::Stick, 2)], station: Station::CraftingTable },
];

pub fn recipe(id: &str) -> Option<&'static RecipeSpec> {
    RECIPES.iter().find(|r| r.id == id)
}

pub fn recipe_for(output: ItemId) -> Option<&'static RecipeSpec> {
    RECIPES.iter().find(|r| r.output == output)
}

/// Smelting: one iron ore + one coal -> one iron ingot after `SMELT_TICKS`.
pub const SMELT_INPUT: ItemId = ItemId::IronOre;
pub const SMELT_OUTPUT: ItemId = ItemId::IronIngot;
pub const SMELT_FUEL: ItemId = ItemId::Coal;

/// The public 13-rung CUA-bench Game Minecraft milestone ladder, in order.
///
/// The rung ids mirror the leaderboard wording (`log`, `crafting_table`, ...,
/// `enter_nether`). Only the first `SUPPORTED_RUNG_COUNT` rungs have a predicate
/// in this cut; the rest are reported `supported: false` and never pay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MilestoneId {
    Log,
    CraftingTable,
    WoodenPickaxe,
    Cobblestone,
    StonePickaxe,
    Furnace,
    IronOre,
    IronIngot,
    KillHostileMob,
    FlintAndSteel,
    Obsidian,
    Portal,
    EnterNether,
}

impl MilestoneId {
    pub const ALL: [MilestoneId; LADDER_LEN] = [
        MilestoneId::Log,
        MilestoneId::CraftingTable,
        MilestoneId::WoodenPickaxe,
        MilestoneId::Cobblestone,
        MilestoneId::StonePickaxe,
        MilestoneId::Furnace,
        MilestoneId::IronOre,
        MilestoneId::IronIngot,
        MilestoneId::KillHostileMob,
        MilestoneId::FlintAndSteel,
        MilestoneId::Obsidian,
        MilestoneId::Portal,
        MilestoneId::EnterNether,
    ];

    pub fn index(self) -> usize {
        MilestoneId::ALL.iter().position(|m| *m == self).unwrap_or(0)
    }

    pub fn id(self) -> &'static str {
        match self {
            MilestoneId::Log => "log",
            MilestoneId::CraftingTable => "crafting_table",
            MilestoneId::WoodenPickaxe => "wooden_pickaxe",
            MilestoneId::Cobblestone => "cobblestone",
            MilestoneId::StonePickaxe => "stone_pickaxe",
            MilestoneId::Furnace => "furnace",
            MilestoneId::IronOre => "iron_ore",
            MilestoneId::IronIngot => "iron_ingot",
            MilestoneId::KillHostileMob => "kill_hostile_mob",
            MilestoneId::FlintAndSteel => "flint_and_steel",
            MilestoneId::Obsidian => "obsidian",
            MilestoneId::Portal => "portal",
            MilestoneId::EnterNether => "enter_nether",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            MilestoneId::Log => "Obtain a log",
            MilestoneId::CraftingTable => "Craft a crafting table",
            MilestoneId::WoodenPickaxe => "Craft a wooden pickaxe",
            MilestoneId::Cobblestone => "Obtain cobblestone",
            MilestoneId::StonePickaxe => "Craft a stone pickaxe",
            MilestoneId::Furnace => "Craft a furnace",
            MilestoneId::IronOre => "Obtain iron ore",
            MilestoneId::IronIngot => "Smelt an iron ingot",
            MilestoneId::KillHostileMob => "Kill a hostile mob",
            MilestoneId::FlintAndSteel => "Craft flint and steel",
            MilestoneId::Obsidian => "Obtain obsidian",
            MilestoneId::Portal => "Build a Nether portal",
            MilestoneId::EnterNether => "Enter the Nether",
        }
    }

    pub fn supported(self) -> bool {
        self.index() < SUPPORTED_RUNG_COUNT
    }

    pub fn from_id(id: &str) -> Option<MilestoneId> {
        MilestoneId::ALL.into_iter().find(|m| m.id() == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ids_round_trip_and_are_unique() {
        let blocks: HashSet<&str> = BlockId::ALL.iter().map(|b| b.id()).collect();
        assert_eq!(blocks.len(), BlockId::ALL.len());
        for b in BlockId::ALL {
            assert_eq!(BlockId::from_id(b.id()), Some(b));
        }
        let items: HashSet<&str> = ItemId::ALL.iter().map(|i| i.id()).collect();
        assert_eq!(items.len(), ItemId::ALL.len());
        for i in ItemId::ALL {
            assert_eq!(ItemId::from_id(i.id()), Some(i));
        }
        let milestones: HashSet<&str> = MilestoneId::ALL.iter().map(|m| m.id()).collect();
        assert_eq!(milestones.len(), LADDER_LEN);
        for m in MilestoneId::ALL {
            assert_eq!(MilestoneId::from_id(m.id()), Some(m));
        }
    }

    #[test]
    fn ladder_is_the_13_public_rungs_in_order_and_all_are_supported() {
        let ids: Vec<&str> = MilestoneId::ALL.iter().map(|m| m.id()).collect();
        assert_eq!(
            ids,
            vec![
                "log", "crafting_table", "wooden_pickaxe", "cobblestone", "stone_pickaxe", "furnace", "iron_ore", "iron_ingot",
                "kill_hostile_mob", "flint_and_steel", "obsidian", "portal", "enter_nether"
            ]
        );
        assert_eq!(MilestoneId::ALL.iter().filter(|m| m.supported()).count(), SUPPORTED_RUNG_COUNT);
        assert_eq!(SUPPORTED_RUNG_COUNT, LADDER_LEN);
        for (i, m) in MilestoneId::ALL.iter().enumerate() {
            assert_eq!(m.index(), i);
            assert!(m.supported());
        }
    }

    #[test]
    fn recipe_inputs_and_outputs_are_real_items() {
        for r in RECIPES {
            assert!(!r.inputs.is_empty(), "{} has no inputs", r.id);
            assert!(r.output_count > 0);
            for (item, n) in r.inputs {
                assert!(*n > 0);
                assert!(ItemId::ALL.contains(item));
            }
        }
        assert_eq!(recipe("planks").unwrap().output, ItemId::Planks);
        assert!(recipe("nope").is_none());
    }

    #[test]
    fn placement_links_round_trip() {
        for b in BlockId::ALL {
            if let Some(item) = b.spec().places_item {
                assert_eq!(item.spec().places, Some(b), "{} -> {} -> ?", b.id(), item.id());
            }
        }
        for i in ItemId::ALL {
            if let Some(b) = i.spec().places {
                assert_eq!(b.spec().places_item, Some(i), "{} -> {} -> ?", i.id(), b.id());
            }
        }
    }
}
