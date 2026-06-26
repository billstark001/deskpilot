use anyhow::Result;
use automation_core::{noop_platform_bundle, PlatformBundle};

#[cfg(windows)]
mod windows_impl;

#[cfg(windows)]
pub use windows_impl::WindowsPlatform;

#[cfg(not(windows))]
#[derive(Debug, Clone, Default)]
pub struct WindowsPlatform;

#[cfg(not(windows))]
impl WindowsPlatform {
    pub fn new() -> Result<Self> {
        Ok(Self)
    }

    pub fn bundle() -> Result<PlatformBundle> {
        Ok(noop_platform_bundle())
    }
}

#[cfg(windows)]
pub fn default_platform_bundle() -> Result<PlatformBundle> {
    WindowsPlatform::bundle()
}

#[cfg(not(windows))]
pub fn default_platform_bundle() -> Result<PlatformBundle> {
    Ok(noop_platform_bundle())
}
