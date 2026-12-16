//! What the engine shows the panel, and the clock it stamps entries with.

use std::collections::BTreeMap;
use std::time::Instant;

use serde::Serialize;
use usher_core::{BtRow, DeviceKey, Level, PanelState, PerRole, Snapshot, Timestamp, panel_state};
use usher_coreaudio::AudioSystem;

use super::{Engine, Shell};

#[derive(Serialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PanelView {
    #[serde(flatten)]
    pub panel: PanelState,
    pub errors: PerRole<Option<String>>,
    /// Live volume and mute of each role's active device; `None` when the read failed.
    pub levels: PerRole<Option<Level>>,
    pub level_errors: PerRole<Option<String>>,
    /// Battery, action and status of the Bluetooth rows, by row key.
    pub bluetooth: BTreeMap<DeviceKey, BtRow>,
    /// The state file is from a newer usher: changes are not saved.
    pub read_only: bool,
    /// The version waiting to install; set by the shell on publish, never by the engine.
    pub update: Option<String>,
}

pub struct Clock {
    pub start: Instant,
    pub wall_at_start: Timestamp,
}

impl Clock {
    pub fn wall(&self, now: Instant) -> Timestamp {
        let ms = now.saturating_duration_since(self.start).as_millis();
        Timestamp(self.wall_at_start.0.saturating_add(ms as u64))
    }
}

impl<A: AudioSystem, S: Shell> Engine<A, S> {
    pub fn view(&self) -> PanelView {
        let empty;
        let snap = match &self.snap {
            Some(s) => s,
            None => {
                empty = Snapshot {
                    devices: Vec::new(),
                    current: PerRole::default(),
                };
                &empty
            }
        };
        let panel = panel_state(&self.state, snap);
        PanelView {
            bluetooth: self.bluetooth.rows(&self.state, snap, &panel),
            panel,
            errors: self.errors.clone(),
            levels: self.levels.levels(),
            level_errors: self.levels.errors(),
            read_only: !self.store.writable(),
            update: None,
        }
    }
}
