//! What moves at a pace of its own in the Music version. The others keep the numbers they always had, which
//! are those at the call sites.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// One page goes over into the next.
    Page,
    /// The panel on the right, and the page that makes room for it.
    Panel,
    /// The lines of the lyrics.
    Lyrics,
    /// Menus and lists.
    Menus,
    /// A cover appears once it has loaded.
    Covers,
    /// Rows of covers follow the wheel and the arrows.
    Shelves,
}

/// How many times as fast as the base time. All at the same pace.
pub fn speed(_m: Move) -> f32 {
    1.
}
/// [`speed`] for what counts in the time of a frame.
pub fn rate(m: Move) -> f64 {
    speed(m).into()
}
/// How long something takes that takes `base` seconds in the other versions.
pub fn secs(m: Move, base: f64) -> f64 {
    base / rate(m)
}
pub fn tune(m: Move, base: Tuning) -> Tuning {
    base.paced(speed(m))
}

#[test]
fn every_motion_has_the_base_pace() {
    for m in [Move::Page, Move::Panel, Move::Lyrics, Move::Menus, Move::Covers, Move::Shelves] {
        assert_eq!((secs(m, 0.26), tune(m, Tuning::SMOOTH)), (0.26, Tuning::SMOOTH), "{m:?}")
    }
}
