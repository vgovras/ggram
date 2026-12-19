//! Layout benchmark (`make bench`): the real window and components filled with synthetic
//! chats, no TDLib client. `GGRAM_BENCH=layout` runs all scenarios, `GGRAM_BENCH=cross`
//! only those with "cross" in the title. A script of resizes, breakpoint crossings
//! and chat openings runs against the frame clock; every frame's layout phase is timed and
//! printed as p50 / p95 / max per scenario.

#[cfg(feature = "bench")]
mod art;
#[cfg(feature = "bench")]
pub mod fixtures;
#[cfg(feature = "bench")]
mod run;
#[cfg(feature = "bench")]
pub mod shots;
#[cfg(feature = "bench")]
mod synthetic;

#[cfg(feature = "bench")]
pub use run::*;

/// The `GGRAM_BENCH` run: always false in a build without the `bench` feature.
pub fn is_enabled() -> bool {
    #[cfg(feature = "bench")]
    return run::is_enabled();
    #[cfg(not(feature = "bench"))]
    false
}
