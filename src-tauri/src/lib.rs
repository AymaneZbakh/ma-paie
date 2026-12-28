pub mod app;
#[cfg(target_os = "ios")]
mod iphone;
#[cfg(target_os = "ios")]
mod tabs;
#[cfg(target_os = "ios")]
mod faceid;
#[cfg(not(target_os = "ios"))]
mod pc;
pub mod holidays;
pub mod online;
pub mod library;
pub mod pay;
pub mod pdf;
pub mod roster;
mod routes;
pub mod store;
pub mod sync;
pub mod view;
