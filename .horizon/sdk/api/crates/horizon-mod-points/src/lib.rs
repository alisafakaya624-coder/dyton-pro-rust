//! Horizon Mod Points (`mod_points`) arguments for `[[inject]]` listeners.

/// Arguments passed to `horizon_client::game::block_entity_ticks::Game<'_>::tick_block_entities` head listeners.
#[derive(Debug, Clone, Default)]
pub struct TickBlockEntitiesArgs {
    pub tick_index: u64,
    pub loaded_chunks: u32,
    pub partial_tick: f32,
}
