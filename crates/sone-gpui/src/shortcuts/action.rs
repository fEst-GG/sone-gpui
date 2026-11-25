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
}

pub struct ActionMeta {
    pub id: ActionId,
    pub key: &'static str,
    pub default: KeyCombo,
    pub is_repeatable: bool,
    pub is_fixed: bool,
}

const fn meta(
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

const fn fixed(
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

pub static REGISTRY: [ActionMeta; 21] = [
    meta(
        ActionId::PlayPause,
        "playPause",
        KeyCombo::plain("Space"),
        true,
    ),
    meta(
        ActionId::NextTrack,
        "nextTrack",
        KeyCombo::with("ArrowRight", true, false, false),
        false,
    ),
    meta(
        ActionId::PreviousTrack,
        "prevTrack",
        KeyCombo::with("ArrowLeft", true, false, false),
        false,
    ),
    meta(
        ActionId::VolumeUp,
        "volumeUp",
        KeyCombo::with("ArrowUp", true, false, false),
        true,
    ),
    meta(
        ActionId::VolumeDown,
        "volumeDown",
        KeyCombo::with("ArrowDown", true, false, false),
        true,
    ),
    meta(
        ActionId::ToggleMute,
        "muteToggle",
        KeyCombo::plain("KeyM"),
        false,
    ),
    meta(
        ActionId::ToggleLike,
        "likeToggle",
        KeyCombo::plain("KeyL"),
        false,
    ),
    meta(
        ActionId::ToggleShuffle,
        "toggleShuffle",
        KeyCombo::with("KeyS", false, false, true),
        false,
    ),
    meta(
        ActionId::ToggleRepeat,
        "toggleRepeat",
        KeyCombo::with("KeyR", false, false, true),
        false,
    ),
    meta(
        ActionId::FocusSearch,
        "focusSearch",
        KeyCombo::with("KeyK", true, false, false),
        true,
    ),
    fixed(
        ActionId::RefreshData,
        "refreshData",
        KeyCombo::with("KeyR", true, true, false),
        false,
    ),
    meta(
        ActionId::ZoomIn,
        "zoomIn",
        KeyCombo::with("Equal", true, false, false),
        true,
    ),
    meta(
        ActionId::ZoomOut,
        "zoomOut",
        KeyCombo::with("Minus", true, false, false),
        true,
    ),
    meta(
        ActionId::ZoomReset,
        "zoomReset",
        KeyCombo::with("Digit0", true, false, false),
        true,
    ),
    meta(
        ActionId::ToggleExclusive,
        "toggleExclusive",
        KeyCombo::with("KeyE", true, false, false),
        false,
    ),
    meta(
        ActionId::ToggleBitPerfect,
        "toggleBitPerfect",
        KeyCombo::with("KeyB", true, false, false),
        false,
    ),
    meta(
        ActionId::ToggleShortcuts,
        "toggleShortcuts",
        KeyCombo::with("Slash", false, true, false),
        true,
    ),
    meta(
        ActionId::CloseWindow,
        "closeWindow",
        KeyCombo::with("KeyW", true, false, false),
        false,
    ),
    meta(
        ActionId::QuitApp,
        "quitApp",
        KeyCombo::with("KeyQ", true, false, false),
        false,
    ),
    fixed(
        ActionId::NavigateBack,
        "navigateBack",
        KeyCombo::with("ArrowLeft", false, false, true),
        true,
    ),
    fixed(
        ActionId::NavigateForward,
        "navigateForward",
        KeyCombo::with("ArrowRight", false, false, true),
        true,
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
            ActionId::ZoomIn | ActionId::ZoomOut | ActionId::ZoomReset | ActionId::ToggleShortcuts
        )
    }
}

pub fn is_reserved(combo: &KeyCombo) -> bool {
    *combo == ESCAPE
        || *combo == RESERVED_REFRESH
        || REGISTRY
            .iter()
            .any(|meta| meta.is_fixed && meta.default == *combo)
}
