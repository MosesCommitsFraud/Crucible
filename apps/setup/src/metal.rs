//! The picture of the setup: metal runs into the mould of the sign as far as the installation is.

use std::sync::LazyLock;

use rune::{Color, El, ElementShader, Live, ShaderSpec, el, icon};

use crate::mark::{MAP, MAP_CORNER, MIDDLE, Mould, WHOLE};

static SHADER: LazyLock<ShaderSpec> = LazyLock::new(|| ShaderSpec::new(include_str!("metal.wgsl")));

/// A puddle at the end of the outer strand, before anything has begun, and a larger one that is about to run.
const WAITS: f32 = 26.0;
const EAGER: f32 = 37.0;
const FULL: f32 = 350.0;
/// Points of the window to one unit of the drawing.
const SCALE: f32 = 1.2;
/// So that the end is seen as such: nothing pours faster than this many degrees in a second.
const FASTEST: f32 = 125.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Mood {
    #[default]
    Waits,
    /// The pointer is on the button.
    Eager,
    /// How much is done, from 0 to 1.
    Pours(f32),
    Full,
    Cold,
}

pub struct Metal {
    mould: Mould,
    pub mood: Mood,
    front: f32,
    /// How fast it runs, in degrees a second.
    rate: f32,
    pour: f32,
    cold: f32,
    full_since: Option<f64>,
    clock: f64,
    /// What the shader reads: how far it is, how much it pours, since when it is full and how cold it is; the time and
    /// how fast it runs; the places where it runs, those of two strands and that of the third.
    flow: Live<[f32; 4]>,
    pace: Live<[f32; 2]>,
    first: Live<[f32; 4]>,
    third: Live<[f32; 2]>,
}

fn towards(from: f32, to: f32, step: f64, quick: f32) -> f32 {
    from + (to - from) * (1.0 - (-step as f32 * quick).exp())
}

impl Metal {
    pub fn new() -> Self {
        Self {
            mould: Mould::new(),
            mood: Mood::Waits,
            front: WAITS,
            rate: 0.0,
            pour: 0.0,
            cold: 0.0,
            full_since: None,
            clock: 0.0,
            flow: Live::new([0.0; 4]),
            pace: Live::new([0.0; 2]),
            first: Live::new([0.0; 4]),
            third: Live::new([0.0; 2]),
        }
    }

    /// How much of the way the metal has run, which is what the number beside it says.
    pub fn share(&self) -> f32 {
        ((self.front - EAGER) / (FULL - EAGER)).clamp(0.0, 1.0)
    }

    pub fn is_full(&self) -> bool {
        self.front >= FULL
    }

    #[cfg(feature = "stills")]
    pub fn run_to(&mut self, share: f32) {
        self.front = EAGER + (FULL - EAGER) * share;
    }

    pub fn step(&mut self, clock: f64) {
        let step = (clock - self.clock).clamp(0.0, 0.1);
        self.clock = clock;
        let before = self.front;
        let (pour, cold) = match self.mood {
            Mood::Waits => (0.0, 0.0),
            Mood::Eager => (0.35, 0.0),
            Mood::Pours(_) => (1.0, 0.0),
            Mood::Full => (0.0, 0.0),
            Mood::Cold => (0.0, 1.0),
        };
        match self.mood {
            Mood::Waits => self.front = towards(self.front, WAITS, step, 5.0),
            Mood::Eager => self.front = towards(self.front, EAGER, step, 5.0),
            Mood::Pours(share) => {
                let to = EAGER + (FULL - EAGER) * share.clamp(0.0, 1.0);
                let next = towards(self.front, to + 1.0, step, 3.0).min(to).max(self.front);
                self.front = next.min(self.front + FASTEST * step as f32);
            }
            Mood::Full => {
                self.front = FULL;
                self.full_since.get_or_insert(clock);
            }
            Mood::Cold => {}
        }
        if self.mood != Mood::Full {
            self.full_since = None;
        }
        if step > 0.0 {
            self.rate = towards(self.rate, (self.front - before) / step as f32, step, 8.0);
        }
        self.pour = towards(self.pour, pour, step, if pour > self.pour { 6.0 } else { 2.6 });
        self.cold = towards(self.cold, cold, step, 2.2);
        self.publish();
    }

    fn publish(&self) {
        let full = self.full_since.map_or(-1.0, |it| (self.clock - it) as f32);
        // The noise in the shader loses its grain with large numbers.
        let time = (self.clock % 3600.0) as f32;
        self.flow.set([self.front, self.pour, full, self.cold]);
        self.pace.set([time, self.rate]);
        let mut fronts = [[0.0; 2]; 3];
        for (to, at) in fronts.iter_mut().zip(self.mould.strands(self.front)) {
            *to = at;
        }
        let [one, two, three] = fronts;
        self.first.set([one[0], one[1], two[0], two[1]]);
        self.third.set(three);
    }

    /// Behind everything else in a window this large. The sign turns around `middle`.
    pub fn picture(&self, (wide, high): (f32, f32), middle: [f32; 2], still: bool) -> El {
        let at = |axis: usize| middle[axis] + (MAP_CORNER[axis] - MIDDLE[axis]) * SCALE;
        // What is seen without the shader.
        let plain = icon(&*WHOLE, MAP * SCALE).color(Color::srgb(0xee5233)).absolute(at(0), at(1));
        let shader = ElementShader::new(&*SHADER)
            .hide_while_compiling()
            .texture(&self.mould.map)
            .uniform_vec2(middle)
            .uniform_f32(SCALE)
            .live_vec4(&self.flow)
            .live_vec2(&self.pace)
            .live_vec4(&self.first)
            .live_vec2(&self.third)
            .uniform_f32(if still { 1.0 } else { 0.0 })
            .clock(!still);
        el().key("metal").absolute(0.0, 0.0).size(wide, high).a11y_hidden().child(plain).shader(shader)
    }
}
