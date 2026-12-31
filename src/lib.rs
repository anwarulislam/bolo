pub mod auth;
pub mod gestures;
pub mod history;
pub mod local;
pub mod models;
#[cfg_attr(not(target_os = "macos"), path = "portable/paste.rs")]
pub mod paste;
#[cfg_attr(not(target_os = "macos"), path = "portable/platform.rs")]
pub mod platform;
pub mod service;
#[cfg_attr(not(target_os = "macos"), path = "portable/shortcut.rs")]
pub mod shortcut;
pub mod transcript;

#[cfg(not(target_os = "macos"))]
#[cfg_attr(windows, path = "portable/win32.rs")]
#[cfg_attr(target_os = "linux", path = "portable/linux.rs")]
pub mod native;
