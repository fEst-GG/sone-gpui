#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseReason {
    NoNetwork,
    LowDiskSpace,
    RateLimited,
    ServerErrors,
    SignedOut,
    WrongKey,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfflineEvent {
    Changed,
    Progress { track_id: u64, percent: u8 },
}
