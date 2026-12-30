//! Android build stand-in for the desktop Spotify Connect receiver.
//!
//! The phone never connects to Spotify's Connect websocket or controls other devices. Only the
//! inert data types stay so shared view state and the transport actions compile unchanged.
use super::*;
use rustify_player::{AbRepeat, AbRepeatAction};

pub(crate) fn ab_clock_ms() -> u64 {
    0
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DeviceKind {
    #[default]
    Unknown,
    Computer,
    Tablet,
    Phone,
    Speaker,
    Tv,
    Avr,
    Stb,
    AudioDongle,
    GameConsole,
    CastVideo,
    CastAudio,
    Automobile,
    Smartwatch,
    Chromebook,
    CarThing,
    Observer,
    HomeThing,
    Other,
}

#[allow(dead_code)]
#[derive(Clone, Default, Debug)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub kind: DeviceKind,
    pub volume_raw: u32,
    pub is_active: bool,
    pub is_self: bool,
    pub is_offline: bool,
    pub is_group: bool,
    pub is_private_session: bool,
    pub can_play: bool,
    pub can_be_controlled: bool,
    pub can_transfer: bool,
    pub disable_volume: bool,
    pub can_logout: bool,
    pub can_rename: bool,
    pub brand: String,
    pub model: String,
    pub software_version: String,
    pub supported_types: Vec<String>,
}

impl DeviceView {
    pub fn volume(&self) -> f32 {
        0.
    }
}

#[allow(dead_code)]
#[derive(Clone, Default, Debug)]
pub struct RemoteTrackView {
    pub uri: String,
    pub uid: String,
    pub provider: String,
    pub metadata: HashMap<String, String>,
    pub album_uri: String,
    pub artist_uri: String,
}

#[allow(dead_code)]
#[derive(Clone, Default, Copy, Debug)]
pub struct RemoteRestrictions {
    pub pause: bool,
    pub resume: bool,
    pub seek: bool,
    pub skip_prev: bool,
    pub skip_next: bool,
    pub shuffle: bool,
    pub repeat: bool,
    pub add_queue: bool,
    pub transfer: bool,
    pub remote_control: bool,
}

#[allow(dead_code)]
#[derive(Clone, Default, Debug)]
pub struct RemotePlayerView {
    pub context_uri: String,
    pub context_url: String,
    pub context_metadata: HashMap<String, String>,
    pub page_metadata: HashMap<String, String>,
    pub track: RemoteTrackView,
    pub prev: Vec<RemoteTrackView>,
    pub next: Vec<RemoteTrackView>,
    pub index_track: u32,
    pub timestamp_ms: i64,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub playback_speed: f64,
    pub is_playing: bool,
    pub is_paused: bool,
    pub is_buffering: bool,
    pub playback_id: String,
    pub session_id: String,
    pub shuffle: bool,
    pub repeat_context: bool,
    pub repeat_track: bool,
    pub restrictions: RemoteRestrictions,
}

impl RemotePlayerView {
    pub fn is_active_playing(&self) -> bool {
        self.is_playing && !self.is_paused
    }
    pub fn position_at(&self, _now_ms: u64) -> u64 {
        self.position_ms.max(0) as u64
    }
}

#[allow(dead_code)]
#[derive(Clone, Default, Debug)]
pub struct ClusterView {
    pub active_device_id: String,
    pub player: RemotePlayerView,
    pub devices: Vec<DeviceView>,
    pub changed_timestamp_ms: i64,
    pub server_timestamp_ms: i64,
    pub needs_state_updates: bool,
    pub received_ms: u64,
}

impl ClusterView {
    pub fn device(&self, id: &str) -> Option<&DeviceView> {
        self.devices.iter().find(|d| d.id == id)
    }
    pub fn active(&self) -> Option<&DeviceView> {
        self.device(&self.active_device_id)
    }
    pub fn active_is_remote(&self, local_id: &str) -> bool {
        !self.active_device_id.is_empty() && self.active_device_id != local_id
    }
}

#[allow(dead_code)]
#[derive(Clone, Debug, Default)]
pub struct ConnectState {
    pub local_id: String,
    pub enabled: bool,
    pub connected: bool,
    pub status: String,
    pub cluster: Option<ClusterView>,
    pub revision: u64,
    pub error_seq: u64,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct AbKey {
    pub device: String,
}

impl AbKey {
    pub(crate) fn current(_state: &ConnectState, _device: &str) -> Option<Self> {
        None
    }
}

#[allow(dead_code)]
pub(crate) struct SeekReceipt;

#[derive(Default)]
pub(crate) struct RemoteAbRepeat {
    markers: AbRepeat,
}

impl RemoteAbRepeat {
    pub(crate) fn markers(&self) -> AbRepeat {
        self.markers
    }
    pub(crate) fn clear(&mut self) {
        self.markers = AbRepeat::Off;
    }
    pub(crate) fn action(
        &mut self,
        _key: Option<AbKey>,
        _action: AbRepeatAction,
        _p: &RemotePlayerView,
        _now_ms: u64,
    ) -> Option<(AbKey, u64)> {
        None
    }
    pub(crate) fn seek(&mut self, _key: Option<AbKey>, _target_ms: u64) -> Option<(AbKey, u64)> {
        None
    }
    pub(crate) fn requested(&mut self, _receipt: SeekReceipt, _at: Instant, _target: u64) {}
    pub(crate) fn tick(
        &mut self,
        _state: &ConnectState,
        _device: Option<&str>,
        _now_ms: u64,
        _now: Instant,
    ) -> Option<(AbKey, u64)> {
        None
    }
}

/// Inert receiver: the phone plays its own audio and does not join the Connect cluster.
pub struct Receiver {
    id: String,
}

impl Receiver {
    pub fn spawn(
        _session: AuthSession,
        _jobs: Jobs,
        _player: Player,
        id: String,
        _on: bool,
        _private: bool,
    ) -> Self {
        Self { id }
    }
    pub fn enable(&self, _on: bool) {}
    pub fn close(&self) {}
    pub fn snapshot(&self) -> ConnectState {
        ConnectState { local_id: self.id.clone(), status: "Off".into(), ..Default::default() }
    }
    pub fn changed(&mut self) -> Option<ConnectState> {
        None
    }
    pub fn set_paused(&self, _target: &str, _paused: bool) {}
    pub fn seek(&self, _target: &str, _ms: u64) {}
    pub(crate) fn seek_ab(&self, _key: AbKey, _ms: u64) -> SeekReceipt {
        SeekReceipt
    }
    pub fn skip(&self, _target: &str, _step: i8) {}
    pub fn set_shuffle(&self, _target: &str, _on: bool) {}
    pub fn set_repeat(&self, _target: &str, _track: bool, _context: bool) {}
    pub fn queue(&self, _target: &str, _uri: &str, _next: bool) {}
    pub fn set_volume(&self, _target: &str, _volume: f32) {}
}
