#[derive(Debug, Clone, Copy)]
pub struct BuildInfo {
    pub version: &'static str,
    pub release_tag: Option<&'static str>,
    pub commit: Option<&'static str>,
    pub channel: Option<&'static str>,
    pub build_time: Option<&'static str>,
}

impl BuildInfo {
    pub const fn current() -> Self {
        Self {
            version: env!("CARGO_PKG_VERSION"),
            release_tag: option_env!("APPMGR_RELEASE_TAG"),
            commit: option_env!("APPMGR_BUILD_COMMIT"),
            channel: option_env!("APPMGR_BUILD_CHANNEL"),
            build_time: option_env!("APPMGR_BUILD_TIME"),
        }
    }

    pub fn supports_auto_update(&self) -> bool {
        self.release_tag.is_some()
    }
}
