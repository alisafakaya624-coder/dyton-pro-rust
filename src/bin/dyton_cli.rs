//! DYTON PRO+ v2.1 Horizon Native Rust CLI diagnostic tool.

use dyton_pro::config::{apply_preset, serialize_config};
use dyton_pro::state::{DytonState, ModuleCategory};

fn main() {
    let mut state = DytonState::new();
    println!("==============================================================");
    println!("  DYTON PRO+ v2.1 — Horizon 26.3 Native Rust Mod Engine");
    println!("==============================================================");
    println!("Toplam Kayıtlı Modül : {}", state.modules.len());
    for cat in ModuleCategory::ALL {
        let count = state.modules.iter().filter(|m| m.category == cat).count();
        println!("  - {:<14} : {} modül", cat.display_name(), count);
    }
    let _ = apply_preset(&mut state, "pvp", 0);
    println!("PvP Preset Aktif     : {} modül", state.enabled_count());
    println!("Konfigürasyon Boyutu : {} bayt", serialize_config(&state).len());
    println!("==============================================================");
}
