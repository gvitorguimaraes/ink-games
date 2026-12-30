#![recursion_limit = "256"]

pub mod api;
pub mod app;
pub mod games;
pub mod register;
pub mod session;
pub mod theme;

#[cfg(feature = "ssr")]
pub mod hub;
#[cfg(feature = "ssr")]
pub mod realtime;

#[cfg(all(test, feature = "ssr"))]
mod realtime_tests;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    use crate::app::App;
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(App);
}
