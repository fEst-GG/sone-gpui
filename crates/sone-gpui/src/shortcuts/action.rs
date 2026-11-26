use super::combo::KeyCombo;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionId {
    PlayPause,
    NextTrack,
    PreviousTrack,
    VolumeUp,
    VolumeDown,
    ToggleMute,
    ToggleLike,
    ToggleShuffle,
    ToggleRepeat,
    FocusSearch,
    RefreshData,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleExclusive,
    ToggleBitPerfect,
    ToggleShortcuts,
    CloseWindow,
    QuitApp,
    NavigateBack,
    NavigateForward,
    ToggleLibrary,
    WidenLibrary,
    NarrowLibrary,
    ToggleLibraryFullscreen,
}

pub struct ActionMeta {
    pub id: ActionId,
    pub key: &'static str,
    pub default: KeyCombo,
    pub is_repeatable: bool,
    pub is_fixed: bool,
}

const fn make_action(
    id: ActionId,
    key: &'static str,
    default: KeyCombo,
    is_repeatable: bool,
) -> ActionMeta {
    ActionMeta {
        id,
        key,
        default,
        is_repeatable,
        is_fixed: false,
    }
}

const fn make_fixed_action(
    id: ActionId,
    key: &'static str,
    default: KeyCombo,
    is_repeatable: bool,
) -> ActionMeta {
    ActionMeta {
        id,
        key,
        default,
        is_repeatable,
        is_fixed: true,
    }
}

pub static REGISTRY: [ActionMeta; 25] = [
    make_action(
        ActionId::PlayPause,
        "playPause",
        KeyCombo::plain("Space"),
        true,
    ),
    make_action(
        ActionId::NextTrack,
        "nextTrack",
        KeyCombo::with("ArrowRight", true, false, false),
        false,
    ),
    make_action(
        ActionId::PreviousTrack,
        "prevTrack",
        KeyCombo::with("ArrowLeft", true, false, false),
        false,
    ),
    make_action(
        ActionId::VolumeUp,
        "volumeUp",
        KeyCombo::with("ArrowUp", true, false, false),
        true,
    ),
    make_action(
        ActionId::VolumeDown,
        "volumeDown",
        KeyCombo::with("ArrowDown", true, false, false),
        true,
    ),
    make_action(
        ActionId::ToggleMute,
        "muteToggle",
        KeyCombo::plain("KeyM"),
        false,
    ),
    make_action(
        ActionId::ToggleLike,
        "likeToggle",
        KeyCombo::plain("KeyL"),
        false,
    ),
    make_action(
        ActionId::ToggleShuffle,
        "toggleShuffle",
        KeyCombo::with("KeyS", false, false, true),
        false,
    ),
    make_action(
        ActionId::ToggleRepeat,
        "toggleRepeat",
        KeyCombo::with("KeyR", false, false, true),
        false,
    ),
    make_action(
        ActionId::FocusSearch,
        "focusSearch",
        KeyCombo::with("KeyK", true, false, false),
        true,
    ),
    make_fixed_action(
        ActionId::RefreshData,
        "refreshData",
        KeyCombo::with("KeyR", true, true, false),
        false,
    ),
    make_action(
        ActionId::ZoomIn,
        "zoomIn",
        KeyCombo::with("Equal", true, false, false),
        true,
    ),
    make_action(
        ActionId::ZoomOut,
        "zoomOut",
        KeyCombo::with("Minus", true, false, false),
        true,
    ),
    make_action(
        ActionId::ZoomReset,
        "zoomReset",
        KeyCombo::with("Digit0", true, false, false),
        true,
    ),
    make_action(
        ActionId::ToggleExclusive,
        "toggleExclusive",
        KeyCombo::with("KeyE", true, false, false),
        false,
    ),
    make_action(
        ActionId::ToggleBitPerfect,
        "toggleBitPerfect",
        KeyCombo::with("KeyB", true, false, false),
        false,
    ),
    make_action(
        ActionId::ToggleShortcuts,
        "toggleShortcuts",
        KeyCombo::with("Slash", false, true, false),
        true,
    ),
    make_action(
        ActionId::CloseWindow,
        "closeWindow",
        KeyCombo::with("KeyW", true, false, false),
        false,
    ),
    make_action(
        ActionId::QuitApp,
        "quitApp",
        KeyCombo::with("KeyQ", true, false, false),
        false,
    ),
    make_fixed_action(
        ActionId::NavigateBack,
        "navigateBack",
        KeyCombo::with("ArrowLeft", false, false, true),
        true,
    ),
    make_fixed_action(
        ActionId::NavigateForward,
        "navigateForward",
        KeyCombo::with("ArrowRight", false, false, true),
        true,
    ),
    make_action(
        ActionId::ToggleLibrary,
        "toggleLibrary",
        KeyCombo::with("KeyL", false, true, true),
        false,
    ),
    make_action(
        ActionId::WidenLibrary,
        "widenLibrary",
        KeyCombo::with("ArrowRight", false, true, true),
        true,
    ),
    make_action(
        ActionId::NarrowLibrary,
        "narrowLibrary",
        KeyCombo::with("ArrowLeft", false, true, true),
        true,
    ),
    make_action(
        ActionId::ToggleLibraryFullscreen,
        "toggleLibraryFullscreen",
        KeyCombo::with("KeyF", false, true, true),
        false,
    ),
];

pub static ESCAPE: KeyCombo = KeyCombo::plain("Escape");
static RESERVED_REFRESH: KeyCombo = KeyCombo::with("KeyR", true, false, false);

impl ActionId {
    pub fn meta(self) -> &'static ActionMeta {
        REGISTRY
            .iter()
            .find(|meta| meta.id == self)
            .expect("every action is in the registry")
    }

    pub fn has_target(self) -> bool {
        !matches!(
            self,
            ActionId::ZoomIn | ActionId::ZoomOut | ActionId::ZoomReset
        )
    }

    pub fn label(self) -> Option<&'static str> {
        let label = match self {
            ActionId::PlayPause => "Play / Pause",
            ActionId::NextTrack => "Next track",
            ActionId::PreviousTrack => "Previous track",
            ActionId::VolumeUp => "Volume up",
            ActionId::VolumeDown => "Volume down",
            ActionId::ToggleMute => "Mute / Unmute",
            ActionId::ToggleLike => "Like / Unlike current track",
            ActionId::ToggleShuffle => "Shuffle on / off",
            ActionId::ToggleRepeat => "Repeat off / all / one",
            ActionId::FocusSearch => "Focus search bar",
            ActionId::RefreshData => "Refresh app data",
            ActionId::ZoomIn => "Zoom in",
            ActionId::ZoomOut => "Zoom out",
            ActionId::ZoomReset => "Reset zoom to 100%",
            ActionId::ToggleExclusive => "Toggle exclusive output",
            ActionId::ToggleBitPerfect => "Toggle bit-perfect mode",
            ActionId::ToggleShortcuts => "Show keyboard shortcuts",
            ActionId::CloseWindow => "Close window",
            ActionId::QuitApp => "Quit SONE",
            ActionId::ToggleLibrary => "Collapse / open Your Library",
            ActionId::WidenLibrary => "Widen Your Library",
            ActionId::NarrowLibrary => "Narrow Your Library",
            ActionId::ToggleLibraryFullscreen => "Your Library full screen",
            ActionId::NavigateBack | ActionId::NavigateForward => return None,
        };
        Some(label)
    }
}

pub fn is_reserved(combo: &KeyCombo) -> bool {
    *combo == ESCAPE
        || *combo == RESERVED_REFRESH
        || REGISTRY
            .iter()
            .any(|meta| meta.is_fixed && meta.default == *combo)
}
