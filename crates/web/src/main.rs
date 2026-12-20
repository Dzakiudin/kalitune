#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))] // dipakai UI wasm; di host hanya diuji
mod errors;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod fmt;
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod i18n;

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod geom;

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod avsync;

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod controls;

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod calib_ops;

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
mod live;

mod studio;

#[cfg(target_arch = "wasm32")]
mod api;
#[cfg(target_arch = "wasm32")]
mod app;
#[cfg(target_arch = "wasm32")]
mod audio;
#[cfg(target_arch = "wasm32")]
mod calib_panel;
#[cfg(target_arch = "wasm32")]
mod practice;
#[cfg(target_arch = "wasm32")]
mod stage;
#[cfg(target_arch = "wasm32")]
mod storage;
#[cfg(target_arch = "wasm32")]
mod wake;

#[cfg(target_arch = "wasm32")]
fn main() {
    leptos::mount::mount_to_body(app::App);
}

/// Di host (cargo test/clippy --workspace) crate ini tidak berbuat apa-apa;
/// UI hanya dibangun untuk wasm32 lewat trunk.
#[cfg(not(target_arch = "wasm32"))]
fn main() {}
