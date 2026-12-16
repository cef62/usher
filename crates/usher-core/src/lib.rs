//! Pure domain for usher: no I/O, no clock, no logging.
//!
//! M3 contract. The engine owns [`State`] (persisted) and [`Runtime`] (in memory).
//! Per coalesced event it passes a [`Snapshot`] to [`reconcile`], executes the
//! returned [`Outcome`]`.actions` (`SetDefault`, `PauseAuto`, `AliasMerged` log,
//! `Persist`) and logs `Outcome.reasons`. UI commands go through [`apply`]:
//! `Ok(true)` means the engine schedules a save; then it runs [`reconcile`].
//! [`panel_state`] renders the [`PanelState`] view
//! model. [`seed`] builds the first-launch state (the engine must save it immediately); [`from_json`] and [`to_json`]
//! (de)serialise it.
#![forbid(unsafe_code)]

mod activity;
mod bluetooth;
mod commands;
mod desired;
mod diagnostics;
mod guard;
pub mod identity;
mod level;
mod model;
mod panel;
mod reason;
mod reconcile;
mod redact;
mod remember;
mod seed;
mod state;
pub use activity::*;
pub use bluetooth::*;
pub use commands::*;
pub use desired::*;
pub use diagnostics::*;
pub use guard::*;
pub use identity::Merge;
#[doc(hidden)]
pub use identity::merge_aliases;
pub use level::*;
pub use model::*;
pub use panel::*;
pub use reason::*;
pub use reconcile::*;
pub use redact::*;
#[doc(hidden)]
pub use remember::remember;
pub use seed::seed;
pub use state::*;

#[cfg(test)]
mod tests {
    #[test]
    fn crate_builds_as_a_workspace_member() {
        assert_eq!(env!("CARGO_PKG_NAME"), "usher-core");
    }
}
