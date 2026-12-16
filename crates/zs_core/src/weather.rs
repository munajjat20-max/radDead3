//! The weather: clear, cloudy, rain and thunder storm, coming and going by themselves, and the
//! lightning of a storm with the thunder that follows each flash. The game draws and plays it.

use crate::rng::Rng;

/// Cloud cover and rain change this much per second, so a front takes about 20 s to arrive.
const RAMP: f32 = 0.05;
/// Seconds between strikes of lightning, and from a flash to its thunder.
const BOLT_GAP: (f32, f32) = (7.0, 22.0);
const THUNDER_DELAY: (f32, f32) = (0.4, 3.0);
/// How fast a flash dies, per second.
const FLASH_FADE: f32 = 3.5;

/// The kind of weather.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Front {
    Clear,
    Cloudy,
    Rain,
    Storm,
}

impl Front {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "clear" => Some(Self::Clear),
            "cloudy" => Some(Self::Cloudy),
            "rain" => Some(Self::Rain),
            "storm" => Some(Self::Storm),
            _ => None,
        }
    }

    /// Share of the sky under cloud, and how hard it rains, once this front has arrived.
    fn targets(self) -> (f32, f32) {
        match self {
            Self::Clear => (0.25, 0.0),
            Self::Cloudy => (0.65, 0.0),
            Self::Rain => (0.9, 0.65),
            Self::Storm => (1.0, 1.0),
        }
    }

    /// Seconds it lasts, shortest and longest.
    fn spell(self) -> (f32, f32) {
        match self {
            Self::Clear => (120.0, 300.0),
            Self::Cloudy => (60.0, 180.0),
            Self::Rain => (60.0, 180.0),
            Self::Storm => (50.0, 120.0),
        }
    }
}

/// The weather right now.
#[derive(Debug, Clone)]
pub struct Weather {
    pub front: Front,
    /// 0 to 1.
    pub cloud: f32,
    /// 0 to 1.
    pub rain: f32,
    /// Brightness of the lightning, 0 to 1.
    pub flash: f32,
    /// Compass direction of the last bolt, radians.
    pub bolt_bearing: f32,
    /// Thunder is due to be heard on this step.
    pub thunder: bool,
    /// The front never changes (for checking one kind of weather).
    pub held: bool,
    left: f32,
    bolt_in: f32,
    thunder_in: Option<f32>,
    rng: Rng,
}

impl Weather {
    pub fn new(front: Front, seed: u32) -> Self {
        let (cloud, rain) = front.targets();
        let mut weather = Self {
            front,
            cloud,
            rain,
            flash: 0.0,
            bolt_bearing: 0.0,
            thunder: false,
            held: false,
            left: 0.0,
            bolt_in: 4.0,
            thunder_in: None,
            rng: Rng::new(seed),
        };
        weather.left = weather.between(front.spell());
        weather
    }

    fn unit(&mut self) -> f32 {
        self.rng.next_u32() as f32 / u32::MAX as f32
    }

    fn between(&mut self, (low, high): (f32, f32)) -> f32 {
        low + (high - low) * self.unit()
    }

    /// Weather changes one stage at a time: clear, cloudy, rain, storm.
    fn next_front(&mut self) -> Front {
        let worse = self.unit() < 0.5;
        match self.front {
            Front::Clear => Front::Cloudy,
            Front::Cloudy if worse => Front::Rain,
            Front::Cloudy => Front::Clear,
            Front::Rain if worse => Front::Storm,
            Front::Rain => Front::Cloudy,
            Front::Storm => Front::Rain,
        }
    }

    /// Moves the weather on by `dt` seconds.
    pub fn tick(&mut self, dt: f32) {
        self.left -= dt;
        if self.left <= 0.0 && !self.held {
            self.front = self.next_front();
            self.left = self.between(self.front.spell());
        }
        let (cloud, rain) = self.front.targets();
        let step = RAMP * dt;
        self.cloud += (cloud - self.cloud).clamp(-step, step);
        self.rain += (rain - self.rain).clamp(-step, step);

        self.flash = (self.flash - FLASH_FADE * dt).max(0.0);
        self.thunder = false;
        if let Some(wait) = self.thunder_in {
            self.thunder_in = (wait > dt).then(|| wait - dt);
            self.thunder = self.thunder_in.is_none();
        }
        if self.front == Front::Storm && self.rain > 0.7 {
            self.bolt_in -= dt;
            if self.bolt_in <= 0.0 {
                self.bolt_in = self.between(BOLT_GAP);
                self.flash = 1.0;
                self.bolt_bearing = self.between((-std::f32::consts::PI, std::f32::consts::PI));
                self.thunder_in = Some(self.between(THUNDER_DELAY));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_storm_flashes_and_the_thunder_comes_after() {
        let mut weather = Weather::new(Front::Storm, 7);
        weather.held = true;
        let (mut flashed_at, mut heard_at) = (None, None);
        for step in 0..2000 {
            weather.tick(0.02);
            if weather.flash == 1.0 && flashed_at.is_none() {
                flashed_at = Some(step);
            }
            if weather.thunder && heard_at.is_none() {
                heard_at = Some(step);
            }
        }
        let (flash, thunder) = (flashed_at.expect("lightning"), heard_at.expect("thunder"));
        assert!(thunder > flash, "{flash} {thunder}");
        assert_eq!(weather.front, Front::Storm, "held");
    }

    #[test]
    fn fine_weather_has_no_lightning_and_fronts_come_one_stage_at_a_time() {
        let order = [Front::Clear, Front::Cloudy, Front::Rain, Front::Storm];
        let at = |front| order.iter().position(|&f| f == front).unwrap();
        let mut weather = Weather::new(Front::Clear, 3);
        let mut before = weather.front;
        let mut seen = [false; 4];
        for _ in 0..200_000 {
            weather.tick(0.5);
            assert!(at(before).abs_diff(at(weather.front)) <= 1);
            before = weather.front;
            seen[at(before)] = true;
            if weather.front == Front::Clear && weather.rain == 0.0 {
                assert_eq!(weather.flash, 0.0);
            }
        }
        assert_eq!(seen, [true; 4]);
    }
}
