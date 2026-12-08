//! Headless driver for GPUI apps. The app runs on GPUI's test platform with
//! no window. Each element an agent must find carries a probe tag, and the
//! probes give the element tree. Input goes to the window as platform events.
//! PNG comes from the headless Metal renderer, so it needs macOS.
//!
//! The probe and the fixture need only `gpui`. The driver needs the `driver`
//! feature, which app builds leave out; without it a probe is the element
//! itself and costs nothing.

pub mod fixture;
mod probe;
#[cfg(feature = "driver")]
mod select;

#[cfg(feature = "driver")]
mod driver;

#[cfg(feature = "driver")]
pub use driver::GpuiDriver;
pub use probe::{Lazy, Probe, ProbeExt};
#[cfg(feature = "driver")]
pub use probe::{ProbeElement, ProbeNode};
