//! Touch controls: where each on-screen control sits, which finger is doing what, and what that
//! means for the player. No engine types, so it is tested here and `zs_game` only feeds fingers in.
//!
//! The layout follows the usual mobile shooter (Delta Force, Call of Duty Mobile, PUBG Mobile):
//! a floating move stick under the left thumb that sprints when pushed past its ring, a drag
//! anywhere else to look, a big fire button under the right thumb (a finger on it can still look
//! round) with a second fire button on the left for players who use a third finger, and smaller
//! buttons for aim, jump, reload, healing, throwing and picking a gun.
//!
//! Positions are in pixels from the top left of the screen, `x` right and `y` down.

use crate::math::Vec2;

/// How far the thumb must go from where it landed before the stick moves the player, as a share
/// of the stick's radius.
const DEAD_ZONE: f32 = 0.12;
/// Pushing the finger this far (a share of the radius) or further sprints.
const SPRINT_ON: f32 = 1.0;
/// Once sprinting, the finger has to come back inside this share to stop.
const SPRINT_OFF: f32 = 0.8;
/// Sprinting needs the stick at least this far forward (1 is straight up).
const SPRINT_MIN_FORWARD: f32 = 0.3;
/// A finger can land this much (a share of the radius) outside a button and still press it.
/// Matches PUBG Mobile / Delta Force hit-target forgiveness (1.25x-1.40x).
const FAT_FINGER: f32 = 1.32;

/// How many weapon slots there are: guns 1 to 8, then 0 for empty hands.
pub const SLOTS: u8 = 9;

/// One on-screen button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Button {
    /// The big fire button on the right.
    Fire,
    /// The second fire button on the left.
    FireLeft,
    /// Toggles looking down the sights.
    Aim,
    Jump,
    /// Ducks (or stands back up).
    Crouch,
    /// Goes prone (or stands back up).
    Prone,
    Reload,
    Heal,
    /// Takes a brick out (or puts it away).
    Brick,
    /// Takes a bottle out (or puts it away).
    Bottle,
    /// Turns the flashlight on or off.
    Light,
    /// Turns the weapon laser sight on or off.
    Laser,
    /// Gets into a vehicle, or out of it, or picks up targeted loot.
    Use,
    /// Turns the look sensitivity down a step.
    SensDown,
    /// Turns the look sensitivity up a step.
    SensUp,
    /// Picks weapon slot `n`, 0 to 8 along the bottom: guns 1 to 8, then empty hands (key 0).
    Slot(u8),
}

/// A round button.
#[derive(Clone, Copy, Debug)]
pub struct Pad {
    pub center: Vec2,
    pub radius: f32,
}

impl Pad {
    fn reaches(&self, at: Vec2) -> bool {
        self.center.distance(at) <= self.radius * FAT_FINGER
    }
}

/// The smallest and largest button size the player can pick, as a multiple of the designed one.
pub const SIZE_RANGE: (f32, f32) = (0.7, 1.3);

/// How the player has changed the layout: every button bigger or smaller, and single buttons
/// dragged somewhere else. Offsets are shares of the screen's width and height, so they hold on
/// any screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Tweaks {
    /// Size of every button, 1 as designed (kept within `SIZE_RANGE`).
    pub size: f32,
    pub moved: Vec<(Button, Vec2)>,
}

impl Default for Tweaks {
    fn default() -> Self {
        Self {
            size: 1.0,
            moved: Vec::new(),
        }
    }
}

impl Tweaks {
    /// How far `button` has been dragged from its designed place.
    pub fn offset(&self, button: Button) -> Vec2 {
        self.moved
            .iter()
            .find(|(b, _)| *b == button)
            .map_or(Vec2::ZERO, |(_, offset)| *offset)
    }

    pub fn set_offset(&mut self, button: Button, offset: Vec2) {
        match self.moved.iter_mut().find(|(b, _)| *b == button) {
            Some(entry) => entry.1 = offset,
            None => self.moved.push((button, offset)),
        }
    }

    /// Puts every button back where it was designed (the size stays).
    pub fn reset_positions(&mut self) {
        self.moved.clear();
    }
}

/// Where everything is for a screen of a given size.
#[derive(Clone, Debug)]
pub struct Layout {
    pub size: Vec2,
    pub buttons: Vec<(Button, Pad)>,
    /// Fingers landing left of this (and below `stick_top`) start the move stick.
    pub stick_zone_right: f32,
    pub stick_top: f32,
    /// How far the thumb travels from where it landed to reach the stick's rim.
    pub stick_radius: f32,
}

impl Layout {
    /// Everything scales with the screen's height, which is what the thumbs reach across.
    pub fn new(width: f32, height: f32) -> Self {
        let u = height;
        let right = |inset: f32| width - inset * u;
        // Right thumb: the big fire button with aim and reload to its left, and a column of
        // posture buttons (jump, duck, prone) to its right, as in Call of Duty Mobile.
        let at = |x: f32, y: f32, r: f32| Pad {
            center: Vec2::new(x, y * u),
            radius: r * u,
        };
        let mut buttons = vec![
            // Exact PUBG Mobile / Delta Force grouping (adapted to RadDead's actual controls):
            // 1. Right-thumb combat arc: Hero Fire, ADS above-right, Reload inner-left.
            (Button::Fire, at(right(0.30), 0.70, 0.125)),
            (Button::Aim, at(right(0.10), 0.49, 0.082)),
            (Button::Reload, at(right(0.49), 0.62, 0.064)),
            // 2. Bottom-right posture row & Jump above corner (exact PUBG bottom-right cluster).
            (Button::Jump, at(right(0.09), 0.67, 0.064)),
            (Button::Crouch, at(right(0.22), 0.89, 0.058)),
            (Button::Prone, at(right(0.09), 0.89, 0.055)),
            // 3. Left-index claw secondary fire (fixed trigger, no drag-to-aim).
            (Button::FireLeft, at(0.11 * u, 0.44, 0.085)),
            // 4. Top-center compact sensitivity controls.
            (Button::SensDown, at(width / 2.0 - 0.09 * u, 0.06, 0.042)),
            (Button::SensUp, at(width / 2.0 + 0.09 * u, 0.06, 0.042)),
            // 5. Mid-right contextual interact (PUBG Drive / Get in / Exit / Take column).
            (Button::Use, at(right(0.33), 0.44, 0.066)),
            // 6. Upper-right tactical optics/utility pair (Light w/ hold popup + Laser).
            (Button::Light, at(right(0.12), 0.22, 0.058)),
            (Button::Laser, at(right(0.26), 0.22, 0.055)),
            // 7. Flanking bottom-center weapon bar (PUBG Med on left, Throwables on right).
            (Button::Heal, at(width / 2.0 - 0.18 * u, 0.80, 0.055)),
            (Button::Brick, at(width / 2.0 + 0.06 * u, 0.80, 0.050)),
            (Button::Bottle, at(width / 2.0 + 0.18 * u, 0.80, 0.050)),
        ];
        for n in 0..SLOTS {
            let along = f32::from(n) - f32::from(SLOTS - 1) / 2.0;
            buttons.push((
                Button::Slot(n),
                Pad {
                    center: Vec2::new(width / 2.0 + along * 0.13 * u, 0.93 * u),
                    radius: 0.05 * u,
                },
            ));
        }
        Self {
            size: Vec2::new(width, height),
            buttons,
            stick_zone_right: 0.42 * width,
            stick_top: 0.25 * u,
            stick_radius: 0.17 * u,
        }
    }

    /// The designed layout with the player's changes on top. A button never leaves the screen.
    pub fn with_tweaks(width: f32, height: f32, tweaks: &Tweaks) -> Self {
        let mut layout = Self::new(width, height);
        let size = tweaks.size.clamp(SIZE_RANGE.0, SIZE_RANGE.1);
        for (button, pad) in &mut layout.buttons {
            let offset = tweaks.offset(*button);
            pad.radius *= size;
            let r = pad.radius;
            pad.center = Vec2::new(
                (pad.center.x + offset.x * width).clamp(r, (width - r).max(r)),
                (pad.center.y + offset.y * height).clamp(r, (height - r).max(r)),
            );
        }
        layout
    }

    /// The button under `at`, the nearest one if fat-finger reach makes two overlap.
    pub fn button_at(&self, at: Vec2) -> Option<Button> {
        self.buttons
            .iter()
            .filter(|(_, pad)| pad.reaches(at))
            .min_by(|(_, a), (_, b)| a.center.distance(at).total_cmp(&b.center.distance(at)))
            .map(|(button, _)| *button)
    }
}

#[derive(Clone, Copy, Debug)]
enum Role {
    /// Moves the player; the point is where the thumb landed.
    Stick(Vec2),
    /// Turns the view.
    Look,
    /// Holds a button down.
    Hold(Button),
}

#[derive(Clone, Copy, Debug)]
struct Finger {
    id: u64,
    last: Vec2,
    role: Role,
}

/// What the player asked for this frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    /// Walking direction and speed: `x` right, `y` forward, at most 1 long.
    pub walk: Vec2,
    pub sprint: bool,
    /// How far fingers dragged to look, in pixels (`x` right, `y` down).
    pub look: Vec2,
    /// Buttons that are down now or were tapped since the last frame.
    pub held: Vec<Button>,
    /// A finger touched down this frame, for "tap to respawn".
    pub touched: bool,
}

/// Every finger on the screen and what each one is doing.
#[derive(Clone, Debug)]
pub struct Touchpad {
    layout: Layout,
    tweaks: Tweaks,
    fingers: Vec<Finger>,
    aim_on: bool,
    sprinting: bool,
    look: Vec2,
    tapped: Vec<Button>,
    touched: bool,
}

impl Touchpad {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            layout: Layout::new(width, height),
            tweaks: Tweaks::default(),
            fingers: Vec::new(),
            aim_on: false,
            sprinting: false,
            look: Vec2::ZERO,
            tapped: Vec::new(),
            touched: false,
        }
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Lays the controls out again for a new screen size; fingers already down keep their jobs.
    pub fn resize(&mut self, width: f32, height: f32) {
        if self.layout.size != Vec2::new(width, height) {
            self.layout = Layout::with_tweaks(width, height, &self.tweaks);
        }
    }

    /// Uses the player's layout changes from now on.
    pub fn set_tweaks(&mut self, tweaks: &Tweaks) {
        if self.tweaks != *tweaks {
            self.tweaks = tweaks.clone();
            self.layout = Layout::with_tweaks(self.layout.size.x, self.layout.size.y, tweaks);
        }
    }

    /// A finger touched down.
    pub fn start(&mut self, id: u64, at: Vec2) {
        self.touched = true;
        self.fingers.retain(|finger| finger.id != id);
        let role = if let Some(button) = self.layout.button_at(at) {
            if button == Button::Aim {
                self.aim_on = !self.aim_on;
            }
            self.tapped.push(button);
            Role::Hold(button)
        } else if at.x < self.layout.stick_zone_right
            && at.y >= self.layout.stick_top
            && !self
                .fingers
                .iter()
                .any(|finger| matches!(finger.role, Role::Stick(_)))
        {
            Role::Stick(at)
        } else {
            Role::Look
        };
        self.fingers.push(Finger { id, last: at, role });
    }

    /// A finger moved.
    pub fn moved(&mut self, id: u64, at: Vec2) {
        let Some(finger) = self.fingers.iter_mut().find(|finger| finger.id == id) else {
            return;
        };
        let delta = at - finger.last;
        finger.last = at;
        // A finger on a fire button can still swing the view, so you can track while shooting.
        if matches!(
            finger.role,
            Role::Look | Role::Hold(Button::Fire | Button::FireLeft)
        ) {
            self.look += delta;
        }
    }

    /// A finger lifted or the system took it away.
    pub fn end(&mut self, id: u64) {
        if let Some(at) = self.fingers.iter().position(|finger| finger.id == id) {
            if matches!(self.fingers.remove(at).role, Role::Stick(_)) {
                self.sprinting = false;
            }
        }
    }

    /// Where the stick's base is and where the thumb is (held inside the rim), while a thumb is on it.
    pub fn stick(&self) -> Option<(Vec2, Vec2)> {
        self.fingers.iter().find_map(|finger| match finger.role {
            Role::Stick(origin) => {
                let reach = (finger.last - origin).clamp_length_max(self.layout.stick_radius);
                Some((origin, origin + reach))
            }
            _ => None,
        })
    }

    /// Whether `button` looks pressed: a finger is on it, or it is the aim toggle and aim is on.
    pub fn is_down(&self, button: Button) -> bool {
        (button == Button::Aim && self.aim_on)
            || self
                .fingers
                .iter()
                .any(|finger| matches!(finger.role, Role::Hold(b) if b == button))
    }

    /// Reads what the fingers add up to and starts the next frame's tally.
    pub fn frame(&mut self) -> Frame {
        let (walk, sprint) = self.read_stick();
        let mut held: Vec<Button> = self
            .fingers
            .iter()
            .filter_map(|finger| match finger.role {
                Role::Hold(button) => Some(button),
                _ => None,
            })
            .collect();
        // A tap that began and ended inside one frame still counts for that frame.
        held.append(&mut self.tapped);
        // The aim button toggles, so its tap is not "held".
        held.retain(|button| *button != Button::Aim);
        if self.aim_on {
            held.push(Button::Aim);
        }
        held.sort_by_key(|button| format!("{button:?}"));
        held.dedup();
        Frame {
            walk,
            sprint,
            look: std::mem::replace(&mut self.look, Vec2::ZERO),
            held,
            touched: std::mem::take(&mut self.touched),
        }
    }

    fn read_stick(&mut self) -> (Vec2, bool) {
        let Some((origin, knob)) = self.stick() else {
            return (Vec2::ZERO, false);
        };
        let raw = self
            .fingers
            .iter()
            .find_map(|finger| match finger.role {
                Role::Stick(_) => Some(finger.last - origin),
                _ => None,
            })
            .unwrap_or(knob - origin);
        let radius = self.layout.stick_radius;
        let reach = raw.length() / radius;
        let direction = raw.normalized_or_zero();
        // Screen up is forward.
        let forward = -direction.y;
        let limit = if self.sprinting {
            SPRINT_OFF
        } else {
            SPRINT_ON
        };
        self.sprinting = reach >= limit && forward >= SPRINT_MIN_FORWARD;
        if reach < DEAD_ZONE {
            return (Vec2::ZERO, false);
        }
        let strength = if self.sprinting {
            1.0
        } else {
            (reach.min(1.0) - DEAD_ZONE) / (1.0 - DEAD_ZONE)
        };
        (Vec2::new(direction.x, forward) * strength, self.sprinting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: f32 = 1077.0;
    const H: f32 = 489.0;

    fn pad() -> Touchpad {
        Touchpad::new(W, H)
    }

    fn pad_of(pad: &Touchpad, button: Button) -> Pad {
        pad.layout()
            .buttons
            .iter()
            .find(|(b, _)| *b == button)
            .unwrap()
            .1
    }

    #[test]
    fn buttons_fit_the_screen_and_never_overlap() {
        for (w, h) in [
            (1077.0, 489.0),
            (800.0, 360.0),
            (2400.0, 1080.0),
            (640.0, 360.0),
            (960.0, 540.0),
        ] {
            let layout = Layout::new(w, h);
            for (button, pad) in &layout.buttons {
                let r = pad.radius;
                assert!(
                    pad.center.x - r >= 0.0
                        && pad.center.x + r <= w
                        && pad.center.y - r >= 0.0
                        && pad.center.y + r <= h,
                    "{button:?} is off a {w}x{h} screen"
                );
            }
            for (i, (a, pa)) in layout.buttons.iter().enumerate() {
                for (b, pb) in &layout.buttons[i + 1..] {
                    assert!(
                        pa.center.distance(pb.center) >= pa.radius + pb.radius,
                        "{a:?} overlaps {b:?} on a {w}x{h} screen"
                    );
                }
            }
        }
    }

    #[test]
    fn a_button_is_found_where_it_is_drawn() {
        let pad = pad();
        for (button, p) in &pad.layout().buttons {
            assert_eq!(pad.layout().button_at(p.center), Some(*button));
        }
        assert_eq!(pad.layout().button_at(Vec2::new(W / 2.0, H / 2.0)), None);
    }

    #[test]
    fn a_thumb_on_the_left_starts_the_stick_and_inside_the_dead_zone_does_nothing() {
        let mut pad = pad();
        pad.start(1, Vec2::new(150.0, 350.0));
        pad.moved(1, Vec2::new(152.0, 349.0));
        let frame = pad.frame();
        assert_eq!(frame.walk, Vec2::ZERO);
        assert!(!frame.sprint);
        assert!(pad.stick().is_some());
    }

    #[test]
    fn pushing_the_stick_up_walks_forward_and_right_goes_right() {
        let mut pad = pad();
        let r = pad.layout().stick_radius;
        pad.start(1, Vec2::new(150.0, 350.0));
        pad.moved(1, Vec2::new(150.0, 350.0 - 0.5 * r));
        let forward = pad.frame();
        assert!(forward.walk.y > 0.3 && forward.walk.y < 0.6 && forward.walk.x.abs() < 1e-4);
        assert!(!forward.sprint);
        pad.moved(1, Vec2::new(150.0 + 0.5 * r, 350.0));
        let sideways = pad.frame();
        assert!(sideways.walk.x > 0.3 && sideways.walk.y.abs() < 1e-4);
    }

    #[test]
    fn pushing_past_the_ring_sprints_and_it_lasts_until_the_thumb_comes_back() {
        let mut pad = pad();
        let r = pad.layout().stick_radius;
        pad.start(1, Vec2::new(150.0, 350.0));
        pad.moved(1, Vec2::new(150.0, 350.0 - 1.1 * r));
        let run = pad.frame();
        assert!(run.sprint);
        assert!((run.walk.length() - 1.0).abs() < 1e-4);
        // Easing off a little keeps the sprint; coming well back ends it.
        pad.moved(1, Vec2::new(150.0, 350.0 - 0.85 * r));
        assert!(pad.frame().sprint);
        pad.moved(1, Vec2::new(150.0, 350.0 - 0.6 * r));
        assert!(!pad.frame().sprint);
    }

    #[test]
    fn pushing_backward_never_sprints() {
        let mut pad = pad();
        let r = pad.layout().stick_radius;
        pad.start(1, Vec2::new(150.0, 300.0));
        pad.moved(1, Vec2::new(150.0, 300.0 + 1.5 * r));
        let frame = pad.frame();
        assert!(!frame.sprint);
        assert!(frame.walk.y < -0.9);
    }

    #[test]
    fn lifting_the_thumb_stops_the_player() {
        let mut pad = pad();
        let r = pad.layout().stick_radius;
        pad.start(1, Vec2::new(150.0, 350.0));
        pad.moved(1, Vec2::new(150.0, 350.0 - 1.2 * r));
        assert!(pad.frame().sprint);
        pad.end(1);
        let frame = pad.frame();
        assert_eq!(frame.walk, Vec2::ZERO);
        assert!(!frame.sprint);
        assert!(pad.stick().is_none());
    }

    #[test]
    fn a_second_thumb_on_the_left_looks_instead_of_starting_a_second_stick() {
        let mut pad = pad();
        pad.start(1, Vec2::new(150.0, 350.0));
        pad.start(2, Vec2::new(200.0, 300.0));
        pad.moved(2, Vec2::new(230.0, 290.0));
        let frame = pad.frame();
        assert_eq!(frame.look, Vec2::new(30.0, -10.0));
    }

    #[test]
    fn dragging_on_empty_screen_looks_and_the_total_is_handed_over_once() {
        let mut pad = pad();
        pad.start(7, Vec2::new(700.0, 200.0));
        pad.moved(7, Vec2::new(710.0, 195.0));
        pad.moved(7, Vec2::new(725.0, 190.0));
        assert_eq!(pad.frame().look, Vec2::new(25.0, -10.0));
        assert_eq!(pad.frame().look, Vec2::ZERO);
    }

    #[test]
    fn a_finger_on_the_fire_button_fires_and_can_still_look() {
        let mut pad = pad();
        let fire = pad_of(&pad, Button::Fire).center;
        pad.start(3, fire);
        pad.moved(3, fire + Vec2::new(0.0, -20.0));
        let frame = pad.frame();
        assert!(frame.held.contains(&Button::Fire));
        assert_eq!(frame.look, Vec2::new(0.0, -20.0));
        pad.end(3);
        assert!(!pad.frame().held.contains(&Button::Fire));
    }

    #[test]
    fn a_quick_tap_still_counts_for_one_frame_and_no_more() {
        let mut pad = pad();
        let reload = pad_of(&pad, Button::Reload).center;
        pad.start(4, reload);
        pad.end(4);
        assert_eq!(pad.frame().held, vec![Button::Reload]);
        assert!(pad.frame().held.is_empty());
    }

    #[test]
    fn the_aim_button_toggles() {
        let mut pad = pad();
        let aim = pad_of(&pad, Button::Aim).center;
        pad.start(5, aim);
        pad.end(5);
        assert!(pad.frame().held.contains(&Button::Aim));
        assert!(pad.is_down(Button::Aim));
        assert!(
            pad.frame().held.contains(&Button::Aim),
            "stays on with no finger"
        );
        pad.start(6, aim);
        pad.end(6);
        assert!(!pad.frame().held.contains(&Button::Aim));
    }

    #[test]
    fn weapon_slots_and_the_throw_buttons_are_found() {
        let mut pad = pad();
        let slot = pad_of(&pad, Button::Slot(2)).center;
        pad.start(8, slot);
        assert_eq!(pad.frame().held, vec![Button::Slot(2)]);
        pad.end(8);
        let brick = pad_of(&pad, Button::Brick).center;
        pad.start(9, brick);
        assert_eq!(pad.frame().held, vec![Button::Brick]);
    }

    #[test]
    fn both_thumbs_work_at_once() {
        let mut pad = pad();
        let r = pad.layout().stick_radius;
        let fire = pad_of(&pad, Button::Fire).center;
        pad.start(1, Vec2::new(150.0, 350.0));
        pad.start(2, fire);
        pad.moved(1, Vec2::new(150.0, 350.0 - r));
        let frame = pad.frame();
        assert!(frame.held.contains(&Button::Fire));
        assert!(frame.walk.y > 0.9);
    }

    #[test]
    fn a_touch_is_reported_once_for_tap_to_respawn() {
        let mut pad = pad();
        assert!(!pad.frame().touched);
        pad.start(1, Vec2::new(600.0, 100.0));
        assert!(pad.frame().touched);
        assert!(!pad.frame().touched);
    }

    #[test]
    fn a_dragged_button_stays_where_it_was_put_and_on_the_screen() {
        let mut pad = pad();
        let mut tweaks = Tweaks::default();
        tweaks.set_offset(Button::Jump, Vec2::new(-0.2, 0.1));
        tweaks.set_offset(Button::Reload, Vec2::new(5.0, 5.0));
        pad.set_tweaks(&tweaks);
        let was = Layout::new(W, H);
        let design = was
            .buttons
            .iter()
            .find(|(b, _)| *b == Button::Jump)
            .unwrap()
            .1;
        let now = pad_of(&pad, Button::Jump);
        assert!((now.center.x - (design.center.x - 0.2 * W)).abs() < 1e-3);
        assert!((now.center.y - (design.center.y + 0.1 * H)).abs() < 1e-3);
        let far = pad_of(&pad, Button::Reload);
        assert!(far.center.x + far.radius <= W && far.center.y + far.radius <= H);
        // It is still found where it is drawn, and survives a resize.
        assert_eq!(pad.layout().button_at(now.center), Some(Button::Jump));
        pad.resize(2400.0, 1080.0);
        assert!(
            (pad_of(&pad, Button::Jump).center.x - (2400.0 - 0.09 * 1080.0 - 0.2 * 2400.0)).abs()
                < 1e-2
        );
        tweaks.reset_positions();
        pad.set_tweaks(&tweaks);
        assert_eq!(
            pad.layout().buttons.len(),
            Layout::new(2400.0, 1080.0).buttons.len()
        );
    }

    #[test]
    fn the_size_setting_scales_every_button_within_its_range() {
        for size in [0.1, SIZE_RANGE.0, 1.0, SIZE_RANGE.1, 9.0] {
            let tweaks = Tweaks {
                size,
                ..Tweaks::default()
            };
            let layout = Layout::with_tweaks(W, H, &tweaks);
            let want = size.clamp(SIZE_RANGE.0, SIZE_RANGE.1);
            for ((_, a), (_, b)) in layout.buttons.iter().zip(&Layout::new(W, H).buttons) {
                assert!((a.radius - b.radius * want).abs() < 1e-3);
                assert!(a.center.x >= a.radius && a.center.x + a.radius <= W);
            }
        }
    }

    #[test]
    fn resizing_keeps_fingers_and_moves_the_buttons() {
        let mut pad = pad();
        pad.start(1, Vec2::new(150.0, 350.0));
        let before = pad_of(&pad, Button::Fire).center;
        pad.resize(2400.0, 1080.0);
        assert!(pad_of(&pad, Button::Fire).center.x > before.x);
        assert!(pad.stick().is_some());
    }
}
