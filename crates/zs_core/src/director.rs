//! AI Director pacing (Task 8): cycles BuildUp -> Peak -> Fade -> Relax.
//! Adjusts spawn frequency and crowd cap without ever changing zombie health or damage.

/// Current pacing phase of the Director.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    BuildUp,
    Peak,
    Fade,
    Relax,
}

/// Seconds held in Peak and Relax phases.
pub const PEAK_SECONDS: f32 = 4.0;
pub const RELAX_SECONDS: f32 = 35.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Director {
    phase: Phase,
    intensity: f32,
    timer: f32,
}

impl Default for Director {
    fn default() -> Self {
        Self { phase: Phase::BuildUp, intensity: 0.0, timer: 0.0 }
    }
}

impl Director {
    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn intensity(&self) -> f32 {
        self.intensity
    }

    /// Raises intensity when the player takes damage.
    pub fn on_player_damage(&mut self, amount: f32) {
        self.intensity = (self.intensity + amount.max(0.0) * 0.02).clamp(0.0, 1.0);
    }

    /// Raises intensity when a zombie dies nearby.
    pub fn on_near_kill(&mut self) {
        self.intensity = (self.intensity + 0.14).clamp(0.0, 1.0);
    }

    /// Advances the Director by `dt` seconds. Intensity does not drop while `fighting` is true.
    pub fn tick(&mut self, dt: f32, fighting: bool) {
        let h = dt.max(0.0);
        match self.phase {
            Phase::BuildUp => {
                if fighting {
                    self.intensity = (self.intensity + 0.12 * h).clamp(0.0, 1.0);
                } else {
                    self.intensity = (self.intensity + 0.03 * h).clamp(0.0, 1.0);
                }
                if self.intensity >= 1.0 {
                    self.phase = Phase::Peak;
                    self.timer = 0.0;
                }
            }
            Phase::Peak => {
                self.timer += h;
                if self.timer >= PEAK_SECONDS {
                    self.phase = Phase::Fade;
                    self.timer = 0.0;
                }
            }
            Phase::Fade => {
                if !fighting {
                    self.intensity = (self.intensity - 0.15 * h).max(0.0);
                }
                if self.intensity <= 0.15 {
                    self.phase = Phase::Relax;
                    self.timer = 0.0;
                }
            }
            Phase::Relax => {
                self.timer += h;
                if self.timer >= RELAX_SECONDS {
                    self.phase = Phase::BuildUp;
                    self.timer = 0.0;
                }
            }
        }
    }

    /// Multiplier on spawn rate (higher during BuildUp/Peak, lower during Relax).
    pub fn spawn_rate_scale(&self) -> f32 {
        match self.phase {
            Phase::BuildUp => 1.0,
            Phase::Peak => 1.5,
            Phase::Fade => 0.6,
            Phase::Relax => 0.25,
        }
    }

    /// Multiplier on max alive zombies (never changes health or damage).
    pub fn max_alive_scale(&self) -> f32 {
        match self.phase {
            Phase::BuildUp => 1.0,
            Phase::Peak => 1.25,
            Phase::Fade => 0.85,
            Phase::Relax => 0.5,
        }
    }
}
