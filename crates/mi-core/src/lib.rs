pub mod lighting_arbiter;
pub mod v070_session_sa_rgb;
mod presentation {
    pub mod canvas;
    pub mod editors;
    pub mod header;
    pub mod i18n;
    pub mod inspector;
    pub mod overlay;
    pub mod radial;
    pub mod session_strip;
    pub mod sidebar;
    pub mod status_menu;
}
pub use presentation::{
    canvas, editors, header, i18n, inspector, overlay, radial, session_strip, sidebar, status_menu,
};
mod hardware {
    pub mod firmware_catalog;
    pub mod firmware_update;
    pub mod karabiner;

    pub mod v070_hardware;
}
pub use hardware::{firmware_catalog, firmware_update, karabiner, v070_hardware};
mod fingerprint;
mod runtime;
mod runtime_inbox;
pub use store::agent_gateway;
pub mod agent_inbox_bus;
pub mod encoder_model_picker;
pub mod perf_telemetry;
#[cfg(feature = "qa-runner")]
pub mod qa_runner;
pub mod six_layer_runtime;
pub mod store;

pub use agent_inbox_bus::{
    agent_badge, canonical_agent_slug, parse_canonical_agent_slug, AgentInboxBus,
    CognitiveLoadTier, MergedInboxFrame,
};
pub use canvas::{
    format_concise_keycap_caption, format_concise_keycap_caption_localized, CanvasAction,
    CanvasLayerTab, CanvasProjection, CanvasRect, ControlCellProjection, ControlSurfaceId,
    EncoderDialProjection, JoystickDirection8, JoystickDirectionBadge, JoystickPadProjection,
    KnobJoystickPreset, ProtectedLayerLockProjection, CANVAS_HEIGHT, CANVAS_PADDING, CANVAS_WIDTH,
    KEY_1U_SIZE, KEY_2U_WIDTH, KEY_GAP,
};
pub use editors::{
    ApplyChangeRowProjection, ApplyPreparationModalProjection, ComparisonRowProjection,
    EditorAction, EditorModalProjection, LightingEditorModalProjection, LightingZoneProjection,
    MacroEditorModalProjection, MacroStepDraft, MultiBranchKind, MultiBranchSlotProjection,
    MultiBranchTarget, MultiEditorModalProjection, MultiTargetOptionProjection,
    ReconnectComparisonModalProjection,
};
pub use encoder_model_picker::{
    ActiveModelPickerSession, EncoderHoldState, EncoderHoldTimerOutcome, EncoderModelPicker,
    EncoderModelPickerState, EncoderReleaseOutcome, EncoderTurnOutcome, ModelPickerCommand,
    ENCODER_HOLD_THRESHOLD, MODEL_PICKER_IDLE_TIMEOUT,
};
pub use firmware_update::{FirmwareAction, FirmwareProjection};
pub use header::{
    CandidateDevice, HeaderAction, HeaderProjection, HeaderReadyState, PowerStatusBadgeProjection,
};
pub use inspector::{
    ActionLibraryRowProjection, CodexKeycapId, EditableSlotInspectorProjection, InspectorAction,
    InspectorBodyProjection, InspectorDrawer, InspectorProjection, JoystickControlMode,
    KeycapCatalogItemProjection, KeycapDescriptor, KeycapRole, MacroLibraryRowProjection,
    ShortcutModifier, ShortcutRecorderState, INSPECTOR_WIDTH,
};
pub use lighting_arbiter::{
    sha256_hex, DualZoneLightingFeedback, FourAppAgentPhase, FourAppLightingArbiter,
    FourAppSlotSnapshot, LightingUpdateResult, PerKeyLightingFeedback, UnifiedInboxRadarState,
};
pub use mi_model::host_router::BottomRowLayout;
pub use mi_model::{ResolvedLocale, UiLanguagePreference};
pub use overlay::{
    ActiveHudContent, CheatSheetKeyCellProjection, CheatSheetNotificationKind,
    CheatSheetProjection, HostOverlayAction, HostOverlayProjection, HudVisibilityState,
    OverlayController, TargetAgentStatusCardProjection, PASSIVE_NOTICE_DURATION,
};
#[cfg(feature = "qa-runner")]
pub use qa_runner::{run_synthetic_scenario, QaLaunchEnv, SyntheticScenario9};
pub use radial::{
    octant_center_for_sector, resolve_radial_slots, strip_trailing_newlines, RadialConfirmMode,
    RadialConsumeOutcome, RadialInputEvent, RadialInputReadiness, RadialIntent, RadialMenuSession,
    RadialMenuState, RadialOctantPoint, RadialOverlayAction, RadialOverlayProjection, RadialPhase,
    RadialPositionSample, RadialPresetKind, RadialRouteStamp, RadialSlot, RadialSlotConfig,
    RadialSlotKind, RadialSlotResolutionContext, SectorIndex, ESCAPE_KEY_CODE,
    RADIAL_CANVAS_SIZE_PT, RADIAL_CARD_HEIGHT_PT, RADIAL_CARD_WIDTH_FACTOR,
    RADIAL_ORBIT_RADIUS_FACTOR, RADIAL_SECTOR_COUNT,
};
pub use session_strip::{
    AmbientColorPreset, FourAppLiveCandidate, FourAppSessionKind, FourAppSlotTable,
    LightingBrightnessPreset, LightingTimeoutPreset, SessionCapsulePillProjection,
    SessionSlotCardProjection, SessionStripAction, SessionStripProjection,
    SimpleLightingPopoverProjection,
};
pub use sidebar::{
    BackupCommand, BoardLayerProjection, BoardLayersProjection, BoardProfileChoice, CanonicalAgent,
    OwnershipBannerState, ProfileCommand, SidebarAction, SidebarProfileRow, SidebarProjection,
};
pub use status_menu::{
    FavoriteSlotCardProjection, FavoriteSlotIndex, PendingPresetImportPreview, PinnedFavoritesGrid,
    PresetExportScope, StatusMenuAction, StatusMenuProjection, FAVORITE_SLOT_COUNT,
};
pub use store::{
    format_popover_cheat_label, DeviceWorkflowAction, HardwareAutoAcceptanceReceipt,
    HardwareLoopEvent, LightingPreviewBeginFuture, LightingPreviewEndFuture, LightingPreviewHandle,
    LightingPreviewPhase, LightingPreviewStarter, LiveSessionSource, NativeLightingPreviewStarter,
    WorkbenchCommand, WorkbenchError, WorkbenchProjection, WorkbenchStore, WorkbenchStoreConfig,
};
pub use v070_hardware::{
    V070HardwareAction, V070HardwareProjection, V070MouseConfigProjection, V070PmStateProjection,
    V070SaRgbProjection,
};
