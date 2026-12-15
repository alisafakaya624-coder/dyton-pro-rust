//! Local Horizon Mod API (`mod_api`) mirror matching `nightly-2026-12-06-11cd443` signatures
//! so `cargo test` validates the exact same trait signatures used by `horizon-launcher native-build`.

pub use horizon_mod_api_macros::{horizon_mod, point, replaceable};

pub mod runtime {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub enum Flow {
        #[default]
        Continue,
        Cancel,
    }
}

pub use runtime::Flow;

pub mod text {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct TextFormError;

    #[derive(Debug, Clone, Default)]
    pub struct Text(pub String);
    impl Text {
        pub fn literal(s: impl Into<String>) -> Self {
            Self(s.into())
        }
    }
}

pub use text::Text;

pub mod item {
    pub mod item_stack {
        use super::super::ItemKey;

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct StackError;

        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct StackWriteError;

        #[non_exhaustive]
        #[derive(Debug, Clone)]
        pub struct ItemStack {
            key: ItemKey,
            count: u32,
        }

        impl ItemStack {
            pub fn new(key: ItemKey, count: u32) -> Option<Self> {
                if count == 0 {
                    None
                } else {
                    Some(Self { key, count })
                }
            }

            pub fn of(key: ItemKey) -> Self {
                Self { key, count: 1 }
            }

            pub fn item(&self) -> ItemKey {
                self.key
            }

            pub fn count(&self) -> u32 {
                self.count
            }

            pub fn set_count(&mut self, count: u32) -> Result<(), StackError> {
                self.count = count;
                Ok(())
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MappingError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotbarSlotError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalRotationError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollisionExclusionsError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RespawnRefusal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerDataRefusal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerWorldRefusal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LevelWriteError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Release,
    Press,
    Repeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldDepth {
    Tested,
    ThroughWalls,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderLevelStage {
    AfterSky,
    AfterOpaqueBlocks,
    AfterTranslucentBlocks,
    AfterWeather,
    AfterLevel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FogType {
    Atmospheric,
    Water,
    Lava,
    PowderSnow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    Main,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipmentSlot {
    MainHand,
    OffHand,
    Feet,
    Legs,
    Chest,
    Head,
    Body,
    Saddle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityReach {
    Interact,
    Container,
    Attack,
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobCategory {
    Monster,
    Creature,
    Ambient,
    Axolotls,
    UndergroundWaterCreature,
    WaterCreature,
    WaterAmbient,
    Misc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriState {
    False,
    Default,
    True,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InteractionResult {
    Success,
    SuccessServer,
    Consume,
    Fail,
    Pass,
    TryWithEmptyHand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraType {
    FirstPerson,
    ThirdPersonBack,
    ThirdPersonFront,
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuiClipRefusal {
    NotFinite,
    TooDeep,
    NoneOpen,
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenOpening {
    Cancel,
    ModScreen,
}

#[non_exhaustive]
#[derive(Debug, Clone, Default)]
pub struct TextEdit {
    pub value: String,
    pub cursor: usize,
    pub highlight: usize,
    pub max_length: usize,
    pub multiline: bool,
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerTickPhase {
    ServerTickStart { world_running: bool },
    ServerTickEnd { world_running: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnockbackEntry {
    Short,
    Full,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlockState(u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockStateError;

pub trait BlockMetadata {}

pub struct BlockStates<'a>(pub std::marker::PhantomData<&'a ()>);
impl BlockMetadata for BlockStates<'_> {}

pub trait HostBlockStates {
    fn block_states(&self) -> BlockStates<'_> {
        BlockStates(std::marker::PhantomData)
    }
}

impl<T: Host + ?Sized> HostBlockStates for T {}

impl BlockState {
    pub fn with(
        self,
        _meta: &dyn BlockMetadata,
        _prop: &str,
        _val: &str,
    ) -> Result<Self, BlockStateError> {
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Identifier(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdentifierError;

impl Identifier {
    pub fn parse(raw: &str) -> Result<Self, IdentifierError> {
        if raw.trim().is_empty() {
            Err(IdentifierError)
        } else {
            Ok(Self(raw.trim().to_string()))
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlockUpdateFlags(i32);

impl BlockUpdateFlags {
    pub const NEIGHBORS: Self = Self(1);
    pub const CLIENTS: Self = Self(2);
    pub const fn bits(self) -> i32 {
        self.0
    }
}

impl std::ops::BitOr for BlockUpdateFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default)]
pub struct BlockHit {
    pub point: [f64; 3],
    pub face: [i32; 3],
    pub inside: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Hit {
    pub block_x: i32,
    pub block_y: i32,
    pub block_z: i32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub block: BlockKey,
}

#[derive(Debug, Clone, Copy)]
pub enum CrosshairTarget {
    Block {
        pos: BlockPos,
        state: BlockState,
        hit: BlockHit,
    },
    Entity {
        entity: EntityRef,
        point: [f64; 3],
    },
}

#[derive(Debug, Clone, Copy)]
pub struct ItemUse {
    pub hand: Hand,
    pub ticks_used: i32,
    pub ticks_remaining: i32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ClientTargeting {
    pub pick_liquids: bool,
    pub hit_through_walls: bool,
    pub entity: Option<EntityRef>,
}

#[derive(Debug, Clone, Copy)]
pub struct EntityRayHit {
    pub entity: EntityRef,
    pub location: [f64; 3],
    pub distance: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct WorldLine {
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub color: u32,
    pub width: f32,
    pub depth: WorldDepth,
}

impl WorldLine {
    pub fn new(from: [f64; 3], to: [f64; 3], color: u32, width: f32, depth: WorldDepth) -> Self {
        Self { from, to, color, width, depth }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WorldQuad {
    pub corners: [[f64; 3]; 4],
    pub color: u32,
    pub depth: WorldDepth,
}

impl WorldQuad {
    pub fn new(corners: [[f64; 3]; 4], color: u32, depth: WorldDepth) -> Self {
        Self { corners, color, depth }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct WorldDrawUsage {
    pub lines: u32,
    pub line_capacity: u32,
    pub quads: u32,
    pub quad_capacity: u32,
    pub instances_used: u32,
    pub instances_capacity: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Camera {
    pub position: [f64; 3],
    pub eye_height: f32,
    pub partial_tick: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub fov_degrees: f32,
    pub near: f32,
    pub far: f32,
    pub view: [f32; 16],
    pub projection: [f32; 16],
    pub dimension: String,
}

#[derive(Debug, Clone, Default)]
pub struct CameraEntity {
    pub position: [f64; 3],
    pub previous: [f64; 3],
    pub x_rot: f32,
    pub y_rot: f32,
    pub x_rot_o: f32,
    pub y_rot_o: f32,
    pub eye_height: f32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FogData {
    pub color: [f32; 4],
    pub environmental_start: f32,
    pub environmental_end: f32,
    pub render_distance_start: f32,
    pub render_distance_end: f32,
    pub sky_end: f32,
    pub cloud_end: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct EffectKey(pub u32);
impl EffectKey {
    pub fn id(self, _: &dyn Host) -> String {
        String::new()
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveEffect {
    pub id: EffectKey,
    pub duration: i32,
    pub amplifier: i32,
    pub ambient: bool,
    pub visible: bool,
    pub show_icon: bool,
}

impl ActiveEffect {
    pub fn new(
        id: EffectKey,
        duration: i32,
        amplifier: i32,
        ambient: bool,
        visible: bool,
        show_icon: bool,
    ) -> Self {
        Self { id, duration, amplifier, ambient, visible, show_icon }
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default)]
pub struct PlayerAbilities {
    pub invulnerable: bool,
    pub flying: bool,
    pub may_fly: bool,
    pub instabuild: bool,
    pub may_build: bool,
    pub fly_speed: f32,
    pub walk_speed: f32,
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default)]
pub struct PlayerFood {
    pub level: i32,
    pub saturation: f32,
    pub exhaustion: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct EntityTypeKey(pub u32);
impl EntityTypeKey {
    pub fn id(self, _: &dyn Host) -> String {
        String::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct BlockKey(pub u32);
impl BlockKey {
    pub fn id(self, _: &dyn Host) -> String {
        String::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct ItemKey(pub u32);
impl ItemKey {
    pub fn id(self, _: &dyn Host) -> String {
        String::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct EntityRef(pub u32);
impl EntityRef {
    pub fn id(self) -> u32 { self.0 }
    pub fn position(self, _: &dyn Host) -> Option<[f64; 3]> { None }
    pub fn eye_position(self, _: &dyn Host) -> Option<[f64; 3]> { None }
    pub fn bounding_box(self, _: &dyn Host) -> Option<[[f64; 3]; 2]> { None }
    pub fn name(self, _: &dyn Host) -> Option<String> { None }
    pub fn kind(self, _: &dyn Host) -> Option<EntityTypeKey> { None }
    pub fn classification(self, _: &dyn Host) -> Option<MobCategory> { None }
    pub fn on_ground(self, _: &dyn Host) -> Option<bool> { None }
    pub fn velocity(self, _: &dyn Host) -> Option<[f64; 3]> { None }
    pub fn set_velocity(self, _: &mut dyn ServerHost, _: [f64; 3]) -> bool { false }
    pub fn rotation(self, _: &dyn Host) -> Option<[f32; 2]> { None }
    pub fn set_rotation(self, _: &mut dyn ServerHost, _: f32, _: f32) -> bool { false }
    pub fn is_in_water(self, _: &dyn Host) -> Option<bool> { None }
    pub fn is_in_lava(self, _: &dyn Host) -> Option<bool> { None }
    pub fn is_crouching(self, _: &dyn Host) -> Option<bool> { None }
    pub fn is_sprinting(self, _: &dyn Host) -> Option<bool> { None }
    pub fn is_passenger(self, _: &dyn Host) -> Option<bool> { None }
    pub fn vehicle(self, _: &dyn Host) -> Option<EntityRef> { None }
    pub fn root_vehicle(self, _: &dyn Host) -> Option<EntityRef> { None }
    pub fn eye_fluid(self, _: &dyn Host) -> Option<Option<String>> { None }
    pub fn fluid_heights(self, _: &dyn Host) -> Option<Vec<(String, f64)>> { None }
    pub fn level(self, _: &dyn Host) -> Option<LevelRef> { None }
    pub fn reset_fall_distance(self, _: &mut dyn ServerHost) -> bool { false }
    pub fn set_no_gravity(self, _: &mut dyn ServerHost, _: bool) -> bool { false }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct LivingRef(pub u32);
impl LivingRef {
    pub fn health(self, _: &dyn Host) -> Option<f32> { None }
    pub fn max_health(self, _: &dyn Host) -> Option<f32> { None }
    pub fn alive(self, _: &dyn Host) -> Option<bool> { None }
    pub fn is_blocking(self, _: &dyn Host) -> Option<bool> { None }
    pub fn hand_item(self, _: &dyn Host, _: Hand) -> Option<item::item_stack::ItemStack> { None }
    pub fn equipment(self, _: &dyn Host, _: EquipmentSlot) -> Option<item::item_stack::ItemStack> { None }
    pub fn set_equipment(
        self,
        _: &mut dyn ServerHost,
        _: EquipmentSlot,
        _: Option<item::item_stack::ItemStack>,
    ) -> Result<bool, item::item_stack::StackWriteError> {
        Ok(false)
    }
    pub fn set_attribute_base(self, _: &mut dyn ServerHost, _: &str, _: f64) -> bool { false }
    pub fn add_effect(self, _: &mut dyn ServerHost, _: &ActiveEffect) -> bool { false }
    pub fn remove_effect(self, _: &mut dyn ServerHost, _: EffectKey) -> bool { false }
    pub fn effect(self, _: &dyn Host, _: EffectKey) -> Option<ActiveEffect> { None }
    pub fn effects(self, _: &dyn Host) -> Option<Vec<ActiveEffect>> { None }
    pub fn swing(self, _: &mut dyn ServerHost, _: Hand, _: bool) -> bool { false }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct LevelRef(pub u32);
impl LevelRef {
    pub fn all_entities(self, _: &dyn Host) -> Option<Vec<EntityRef>> { None }
    pub fn entities_in(self, _: &dyn Host, _: [f64; 3], _: [f64; 3]) -> Option<Vec<EntityRef>> { None }
    pub fn ray_trace_entities(
        self,
        _: &dyn Host,
        _: [f64; 3],
        _: [f64; 3],
        _: f64,
        _: Option<EntityRef>,
    ) -> Option<Vec<EntityRayHit>> {
        None
    }
    pub fn block(self, _: &dyn Host, _: [i32; 3]) -> Option<BlockKey> { None }
    pub fn block_property(self, _: &dyn Host, _: [i32; 3], _: &str) -> Option<String> { None }
    pub fn fluid_height(self, _: &dyn Host, _: [i32; 3]) -> Option<f32> { None }
    pub fn block_state(self, _: &dyn Host, _: [i32; 3]) -> Option<BlockState> { None }
    pub fn block_break_speed(
        self,
        _: &dyn Host,
        _: [i32; 3],
        _: Option<&item::item_stack::ItemStack>,
    ) -> Option<f32> {
        None
    }
    pub fn day_time(self, _: &dyn Host) -> Option<i64> { None }
    pub fn clock_time(self, _: &dyn Host) -> Option<i64> { None }
    pub fn game_time(self, _: &dyn Host) -> Option<i64> { None }
    pub fn set_clock_time(self, _: &mut dyn ServerHost, _: i64) -> bool { false }
    pub fn is_raining(self, _: &dyn Host) -> Option<bool> { None }
    pub fn is_thundering(self, _: &dyn Host) -> Option<bool> { None }
    pub fn set_weather(self, _: &mut dyn ServerHost, _: i32, _: i32, _: bool, _: bool) -> bool { false }
    pub fn set_weather_levels(self, _: &mut dyn ServerHost, _: f32, _: f32) -> bool { false }
    pub fn destroy_block(
        self,
        _: &mut dyn ServerHost,
        _: [i32; 3],
        _: bool,
        _: Option<&item::item_stack::ItemStack>,
        _: bool,
    ) -> Result<Option<Vec<item::item_stack::ItemStack>>, item::item_stack::StackWriteError> {
        Ok(None)
    }
    pub fn remove_block(self, _: &mut dyn ServerHost, _: [i32; 3], _: bool) -> bool { false }
    pub fn set_block(
        self,
        _: &mut dyn ServerHost,
        _: [i32; 3],
        _: BlockState,
        _: BlockUpdateFlags,
    ) -> Result<bool, LevelWriteError> {
        Ok(false)
    }
    pub fn online_players(self, _: &dyn Host) -> Option<Vec<PlayerRef>> { None }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PlayerRef(pub u128);
impl PlayerRef {
    pub fn entity(self) -> EntityRef { EntityRef(self.0 as u32) }
    pub fn uuid(self) -> u128 { self.0 }
    pub fn level(self, _: &dyn Host) -> Option<LevelRef> { None }
    pub fn name(self, _: &dyn Host) -> Option<String> { None }
    pub fn is_creative(self, _: &dyn Host) -> Option<bool> { None }
    pub fn is_spectator(self, _: &dyn Host) -> Option<bool> { None }
    pub fn may_fly(self, _: &dyn Host) -> Option<bool> { None }
    pub fn abilities(self, _: &dyn Host) -> Option<PlayerAbilities> { None }
    pub fn set_abilities(self, _: &mut dyn ServerHost, _: PlayerAbilities) -> bool { false }
    pub fn food(self, _: &dyn Host) -> Option<PlayerFood> { None }
    pub fn set_food_level(self, _: &mut dyn ServerHost, _: i32) -> bool { false }
    pub fn set_saturation(self, _: &mut dyn ServerHost, _: f32) -> bool { false }
    pub fn set_exhaustion(self, _: &mut dyn ServerHost, _: f32) -> bool { false }
    pub fn set_velocity(self, _: &mut dyn ServerHost, _: [f64; 3]) -> bool { false }
    pub fn selected_slot(self, _: &dyn Host) -> Option<usize> { None }
    pub fn set_selected_slot(self, _: &mut dyn ServerHost, _: usize) -> bool { false }
    pub fn attack_strength_scale(self, _: &dyn Host, _: f32) -> Option<f32> { None }
    pub fn inventory(self, _: &dyn Host) -> Option<Vec<item::item_stack::ItemStack>> { None }
    pub fn inventory_slots(self, _: &dyn Host) -> Option<Vec<(u32, item::item_stack::ItemStack)>> { None }
    pub fn set_inventory_slot(
        self,
        _: &mut dyn ServerHost,
        _: u32,
        _: Option<item::item_stack::ItemStack>,
    ) -> Result<(), PlayerDataRefusal> {
        Ok(())
    }
    pub fn within_entity_reach(self, _: &dyn Host, _: EntityRef, _: EntityReach) -> Option<bool> { None }
    pub fn destroy_block(self, _: &mut dyn ServerHost, _: [i32; 3], _: bool) -> bool { false }
    pub fn place_block(
        self,
        _: &mut dyn ServerHost,
        _: LevelRef,
        _: [i32; 3],
        _: BlockState,
        _: bool,
    ) -> Result<(), PlayerWorldRefusal> {
        Ok(())
    }
    pub fn respawn(self, _: &mut dyn ServerHost) -> Result<(), RespawnRefusal> { Ok(()) }
}

pub trait DrawContext {
    fn fill(&mut self, _rect: [f32; 4], _argb: u32) {}
    fn fill_gradient(&mut self, _rect: [f32; 4], _top: u32, _bottom: u32) {}
    fn quad(&mut self, _corners: [[f32; 2]; 4], _argb: u32) {}
    fn text(&mut self, _text: &str, _at: [f32; 2], _argb: u32, _shadow: bool) {}
    fn text_width(&self, text: &str) -> f32 { text.len() as f32 * 6.0 }
    fn size(&self) -> [f32; 2] { [1280.0, 720.0] }
    fn push_clip(&mut self, _rect: [f32; 4]) -> Result<(), GuiClipRefusal> { Ok(()) }
    fn pop_clip(&mut self) -> Result<(), GuiClipRefusal> { Ok(()) }
    fn gui_tooltip(&mut self, _lines: &[Text], _at: [f32; 2]) -> Result<(), text::TextFormError> { Ok(()) }
}

pub trait WorldDrawContext {
    fn lines(&mut self, _lines: &[WorldLine]) -> Result<(), DrawError> { Ok(()) }
    fn quads(&mut self, _quads: &[WorldQuad]) -> Result<(), DrawError> { Ok(()) }
    fn usage(&self) -> WorldDrawUsage {
        WorldDrawUsage {
            lines: 0,
            line_capacity: 65536,
            quads: 0,
            quad_capacity: 16384,
            instances_used: 0,
            instances_capacity: 4096,
        }
    }
}

pub trait LoopContext {}

pub trait LevelRandomHost {}

pub trait Players {
    fn acting_player(&self) -> Option<PlayerRef> { None }
    fn player_by_name(&self, _: &str) -> Option<PlayerRef> { None }
    fn server_players(&self) -> Vec<PlayerRef> { Vec::new() }
}

pub trait Levels {
    fn list_levels(&self) -> Vec<LevelRef> { Vec::new() }
}

struct DummyPlayers;
impl Players for DummyPlayers {}
struct DummyLevels;
impl Levels for DummyLevels {}

static DUMMY_PLAYERS: DummyPlayers = DummyPlayers;
static DUMMY_LEVELS: DummyLevels = DummyLevels;

pub trait Host {
    fn living(&self, _e: EntityRef) -> Option<LivingRef> { None }
    fn entity(&self, _id: u32) -> Option<EntityRef> { None }
    fn player(&self, _uuid: u128) -> Option<PlayerRef> { None }
    fn level(&self, _dim: &str) -> Option<LevelRef> { None }
    fn effect_key(&self, _id: &str) -> Option<EffectKey> { None }
    fn block_key(&self, _id: &str) -> Option<BlockKey> { None }
    fn item_key(&self, _id: &Identifier) -> Option<ItemKey> { None }
    fn block_state_default(&self, _key: BlockKey) -> Option<BlockState> { None }
    fn block_collision(&self, _pos: [i32; 3]) -> Vec<[f64; 6]> { Vec::new() }
}

pub trait ServerHost: Host {
    fn players(&self) -> &dyn Players { &DUMMY_PLAYERS }
    fn levels(&self) -> &dyn Levels { &DUMMY_LEVELS }
    fn set_tick_rate(&mut self, _rate: f32) -> bool { false }
    fn tick_stats(&self) -> (f32, f64) { (20.0, 50.0) }
}

pub trait ClientHost: Host {
    fn cursor(&self) -> [f32; 2] { [0.0, 0.0] }
    fn millis(&self) -> u64 { 0 }
    fn playing(&self) -> bool { false }
    fn is_key_down(&self, _key: &str) -> bool { false }
    fn mod_screen(&self) -> Option<&str> { None }
    fn mod_screen_open(&mut self, _mod_id: &str) -> bool { true }
    fn mod_screen_close(&mut self, _mod_id: &str) {}
    fn close_screen(&mut self) -> bool { false }
    fn screen_title(&self) -> Option<String> { None }
    fn camera(&self) -> Option<Camera> { None }
    fn camera_type(&self) -> CameraType { CameraType::FirstPerson }
    fn set_camera_type(&self, _ty: CameraType) {}
    fn local_player(&self) -> Option<PlayerRef> { None }
    fn project(&self, _pos: [f64; 3]) -> Option<[f32; 3]> { None }
    fn raycast(&self, _distance: f32) -> Option<Hit> { None }
    fn crosshair_target(&self) -> Option<CrosshairTarget> { None }
    fn local_item_use(&self) -> Option<ItemUse> { None }
    fn targeting(&self) -> ClientTargeting { ClientTargeting::default() }
    fn set_targeting(&self, _targeting: ClientTargeting) -> bool { false }
    fn push_player(&mut self, _vel: [f32; 3]) {}
    fn select_hotbar_slot(&mut self, _slot: u8) -> Result<(), HotbarSlotError> { Ok(()) }
    fn set_collision_exclusions(&mut self, _boxes: &[[f64; 6]]) -> Result<(), CollisionExclusionsError> { Ok(()) }
    fn set_local_rotation(&mut self, _yaw: f32, _pitch: f32) -> Result<(), LocalRotationError> { Ok(()) }
    fn click_mapping(&mut self, _mapping: &str) -> Result<(), MappingError> { Ok(()) }
    fn set_mapping_down(&mut self, _mapping: &str, _down: bool) -> Result<(), MappingError> { Ok(()) }
    fn chat_line(&mut self, _text: Text) -> Result<(), text::TextFormError> { Ok(()) }
    fn send_chat(&mut self, _msg: &str) -> Result<(), String> { Ok(()) }
    fn clipboard_text(&self) -> Option<String> { None }
}

pub enum HostSide<'a> {
    Server(&'a mut dyn ServerHost),
    Client(&'a mut dyn ClientHost),
}

pub mod prelude {
    pub use super::{
        ClientHost, DrawContext, Host, LevelRandomHost, Levels, LoopContext, Players, ServerHost,
        WorldDrawContext,
    };
}

pub struct LifecycleContext {}

pub struct ServerStartedEvent {
    pub dedicated: bool,
}

pub struct ServerTickEvent<'a> {
    pub context: &'a LifecycleContext,
    pub phase: ServerTickPhase,
}

pub struct ClientTickPreEvent {}
pub struct ClientTickPostEvent {}

pub struct PlayerTickPreEvent {
    pub player: PlayerRef,
}

pub struct PlayerTickPostEvent {
    pub player: PlayerRef,
}

pub struct InputKeyEvent<'a> {
    pub key: &'a str,
    pub layout_key: Option<&'a str>,
    pub raw_code: u32,
    pub action: KeyAction,
    pub modifiers: u32,
}

pub struct MouseButtonPreEvent {
    pub button: i32,
    pub pressed: bool,
    pub modifiers: u32,
    pub cancelled: bool,
}

pub struct MouseScrollingEvent {
    pub scroll: [f64; 2],
    pub accumulated: [i32; 2],
    pub buttons: [bool; 3],
    pub cursor: [f32; 2],
    pub modifiers: u32,
    pub cancelled: bool,
}

pub struct ScreenView<'a> {
    pub id: &'static str,
    pub menu: Option<&'a str>,
    pub title: Option<&'a Text>,
    pub rect: [f32; 4],
    pub slots: usize,
    pub mouse: [f32; 2],
    pub partial_tick: f32,
}

pub struct ScreenRenderPostEvent<'a> {
    pub draw: &'a mut dyn DrawContext,
    pub screen: &'a ScreenView<'a>,
}

pub struct ScreenMouseScrolledPreEvent<'a> {
    pub screen: &'a ScreenView<'a>,
    pub scroll: [f64; 2],
    pub modifiers: u32,
    pub cancelled: bool,
}

pub struct ScreenKeyPressedPreEvent<'a> {
    pub screen: &'a ScreenView<'a>,
    pub key: &'a str,
    pub repeat: bool,
    pub modifiers: u32,
    pub cancelled: bool,
}

pub struct ScreenCharTypedPreEvent<'a> {
    pub screen: &'a ScreenView<'a>,
    pub c: char,
    pub modifiers: u32,
    pub field: &'a mut Option<TextEdit>,
    pub cancelled: bool,
}

pub struct ScreenOpeningEvent<'a> {
    pub current: &'a ScreenView<'a>,
    pub new: &'a ScreenView<'a>,
}

pub struct ScreenClosingEvent<'a> {
    pub screen: &'a ScreenView<'a>,
}

pub struct CameraPoseEvent<'a> {
    pub partial: f32,
    pub position: &'a mut [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
}

pub struct TickTargetMillisEvent {
    pub millis: f32,
}

pub struct PlayerBreakSpeedEvent {
    pub player: u32,
    pub pos: [i32; 3],
    pub state: u32,
    pub original_speed: f32,
    pub new_speed: f32,
    pub cancelled: bool,
}

pub struct FoodLevelChangedEvent<'a> {
    pub player: u128,
    pub name: &'a str,
    pub from: i32,
    pub to: i32,
    pub cancelled: bool,
}

pub struct WeatherChangeEvent<'a> {
    pub dimension: &'a str,
    pub raining: bool,
    pub thundering: bool,
    pub cancelled: bool,
}

pub struct GuiRenderPostEvent<'a> {
    pub batch: &'a mut dyn DrawContext,
    pub gui_hidden: bool,
    pub focused: bool,
}

pub struct WorldRenderView {
    pub camera: [f64; 3],
    pub partial_tick: f32,
    pub game_time: i64,
}

pub struct RenderLevelStageEvent<'a> {
    pub stage: RenderLevelStage,
    pub view: &'a WorldRenderView,
    pub draw: &'a mut dyn WorldDrawContext,
}

pub struct MovementInputEvent {
    pub forward: f32,
    pub strafe: f32,
    pub jump: bool,
    pub sneak: bool,
    pub forward_key: bool,
    pub backward_key: bool,
    pub left_key: bool,
    pub right_key: bool,
    pub sprint: bool,
}

pub struct ClientChatEvent<'a> {
    pub player_id: i32,
    pub player_uuid: u128,
    pub original_message: &'a str,
    pub message: &'a mut String,
    pub cancelled: bool,
}

pub struct CommandEvent<'a> {
    pub command: &'a str,
    pub cancelled: bool,
}

pub struct ComputeFovEvent {
    pub partial: f32,
    pub camera: [f64; 3],
    pub degrees: f32,
}

pub struct ComputeFogColorEvent<'a> {
    pub partial: f32,
    pub camera: [f64; 3],
    pub fog_type: FogType,
    pub rgb: &'a mut [f32; 3],
}

pub struct RenderFogEvent<'a> {
    pub partial: f32,
    pub camera: [f64; 3],
    pub fog_type: FogType,
    pub fog: &'a mut FogData,
}

pub struct CameraSubmersionEvent<'a> {
    pub camera: [f64; 3],
    pub fog_type: &'a mut FogType,
}

pub struct CameraDistanceEvent<'a> {
    pub partial: f32,
    pub mirrored: bool,
    pub entity: &'a CameraEntity,
    pub distance: f32,
}

pub struct ClientAttackTargetEvent<'a> {
    pub targets: &'a mut Vec<EntityRef>,
    pub cancelled: bool,
}

pub struct AttackEntityEvent<'a> {
    pub dimension: &'a str,
    pub entity: i32,
    pub kind: &'a str,
    pub pos: [f64; 3],
    pub cancelled: bool,
}

pub struct HurtSource<'a> {
    pub kind: &'a str,
    pub direct_entity: i32,
    pub causing_entity: i32,
    pub position: Option<[f64; 3]>,
}

pub struct LivingKnockbackEvent<'a> {
    pub entity: i32,
    pub kind: &'a str,
    pub source: &'a HurtSource<'a>,
    pub attacker: i32,
    pub attacker_main: Option<&'a item::item_stack::ItemStack>,
    pub attacker_off: Option<&'a item::item_stack::ItemStack>,
    pub entry: KnockbackEntry,
    pub strength: f64,
    pub x: f64,
    pub z: f64,
    pub cancelled: bool,
}

pub struct ExplosionKnockbackEvent<'a> {
    pub dimension: &'a str,
    pub center: [f64; 3],
    pub blocks: &'a [[i32; 3]],
    pub entity: Option<u32>,
    pub knockback_velocity: &'a mut [f64; 3],
}

pub struct CriticalHitEvent<'a> {
    pub target_kind: &'a str,
    pub vanilla_critical: bool,
    pub critical: bool,
    pub damage_multiplier: f32,
}

pub struct LivingFallEvent<'a> {
    pub entity: u32,
    pub kind: &'a str,
    pub distance: f64,
    pub multiplier: f32,
    pub cancelled: bool,
}

pub struct LivingDeathEvent<'a> {
    pub entity: u32,
    pub kind: &'a str,
    pub source: &'a HurtSource<'a>,
    pub weapon: Option<&'a item::item_stack::ItemStack>,
    pub cancelled: bool,
}

pub struct PlayerRespawnedEvent<'a> {
    pub player: u128,
    pub name: &'a str,
}

pub struct LeftClickBlockEvent {
    pub pos: [i32; 3],
    pub face: [i32; 3],
    pub state: BlockState,
    pub cancelled: bool,
}

pub struct BlockClick<'a> {
    pub pos: [i32; 3],
    pub hit: BlockHit,
    pub hand: Hand,
    pub stack: Option<&'a item::item_stack::ItemStack>,
    pub player: u128,
    pub entity_id: i32,
}

pub struct RightClickBlockEvent<'a> {
    pub click: &'a BlockClick<'a>,
    pub use_block: &'a mut TriState,
    pub use_item: &'a mut TriState,
    pub cancellation_result: &'a mut InteractionResult,
    pub cancelled: bool,
}

pub trait Hooks: Default + Send + Sync + 'static {
    fn server_started(&self, _: &mut dyn ServerHost, _: &mut ServerStartedEvent) {}
    fn server_tick(&self, _: &mut dyn ServerHost, _: &mut ServerTickEvent<'_>) {}
    fn client_tick_pre(&self, _: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {}
    fn client_tick_post(&self, _: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {}
    fn player_tick_pre(&self, _: HostSide<'_>, _: &mut PlayerTickPreEvent) {}
    fn player_tick_post(&self, _: HostSide<'_>, _: &mut PlayerTickPostEvent) {}
    fn input_key(&self, _: &mut dyn ClientHost, _: &mut InputKeyEvent<'_>) {}
    fn mouse_button_pre(&self, _: &mut dyn ClientHost, _: &mut MouseButtonPreEvent) -> Flow { Flow::Continue }
    fn mouse_scrolling(&self, _: &mut dyn ClientHost, _: &mut MouseScrollingEvent) -> Flow { Flow::Continue }
    fn screen_render_post(&self, _: &dyn ClientHost, _: &mut ScreenRenderPostEvent<'_>) {}
    fn screen_mouse_scrolled_pre(&self, _: &dyn ClientHost, _: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow { Flow::Continue }
    fn screen_key_pressed_pre(&self, _: &dyn ClientHost, _: &mut ScreenKeyPressedPreEvent<'_>) -> Flow { Flow::Continue }
    fn screen_char_typed_pre(&self, _: &dyn ClientHost, _: &mut ScreenCharTypedPreEvent<'_>) -> Flow { Flow::Continue }
    fn screen_opening(&self, _: &dyn ClientHost, _: &mut ScreenOpeningEvent<'_>) -> Option<ScreenOpening> { None }
    fn screen_closing(&self, _: &dyn ClientHost, _: &mut ScreenClosingEvent<'_>) {}
    fn gui_render_post(&self, _: &dyn ClientHost, _: &mut GuiRenderPostEvent<'_>) {}
    fn render_level_stage(&self, _: &dyn ClientHost, _: &mut RenderLevelStageEvent<'_>) {}
    fn movement_input(&self, _: &dyn ClientHost, _: &mut MovementInputEvent) {}
    fn client_chat(&self, _: &mut dyn ClientHost, _: &mut ClientChatEvent<'_>) -> Flow { Flow::Continue }
    fn command(&self, _: &mut dyn ClientHost, _: &mut CommandEvent<'_>) -> Flow { Flow::Continue }
    fn compute_fov(&self, _: &dyn ClientHost, _: &mut ComputeFovEvent) {}
    fn compute_fog_color(&self, _: &dyn ClientHost, _: &mut ComputeFogColorEvent<'_>) {}
    fn render_fog(&self, _: &dyn ClientHost, _: &mut RenderFogEvent<'_>) {}
    fn camera_submersion(&self, _: &dyn ClientHost, _: &mut CameraSubmersionEvent<'_>) {}
    fn camera_distance(&self, _: &dyn ClientHost, _: &mut CameraDistanceEvent<'_>) {}
    fn camera_pose(&self, _: &dyn ClientHost, _: &mut CameraPoseEvent<'_>) {}
    fn tick_target_millis(&self, _: &dyn ClientHost, _: &mut TickTargetMillisEvent) {}
    fn client_attack_target(&self, _: &mut dyn ClientHost, _: &mut ClientAttackTargetEvent<'_>) -> Flow { Flow::Continue }
    fn attack_entity(&self, _: &mut dyn ServerHost, _: &mut AttackEntityEvent<'_>) -> Flow { Flow::Continue }
    fn living_knockback(&self, _: &mut dyn LevelRandomHost, _: &mut LivingKnockbackEvent<'_>) -> Flow { Flow::Continue }
    fn explosion_knockback(&self, _: &mut dyn ServerHost, _: &mut ExplosionKnockbackEvent<'_>) {}
    fn critical_hit(&self, _: &mut dyn ServerHost, _: &mut CriticalHitEvent<'_>) {}
    fn living_fall(&self, _: &dyn LoopContext, _: &mut LivingFallEvent<'_>) -> Flow { Flow::Continue }
    fn living_death(&self, _: &mut dyn ServerHost, _: &mut LivingDeathEvent<'_>) -> Flow { Flow::Continue }
    fn player_respawned(&self, _: &mut dyn ServerHost, _: &mut PlayerRespawnedEvent<'_>) {}
    fn player_break_speed(&self, _: HostSide<'_>, _: &mut PlayerBreakSpeedEvent) -> Flow { Flow::Continue }
    fn food_level_changed(&self, _: &mut dyn ServerHost, _: &mut FoodLevelChangedEvent<'_>) -> Flow { Flow::Continue }
    fn weather_change(&self, _: &mut dyn ServerHost, _: &mut WeatherChangeEvent<'_>) -> Flow { Flow::Continue }
    fn left_click_block(&self, _: &mut dyn ServerHost, _: &mut LeftClickBlockEvent) -> Flow { Flow::Continue }
    fn right_click_block(&self, _: HostSide<'_>, _: &mut RightClickBlockEvent<'_>) -> Flow { Flow::Continue }
}
