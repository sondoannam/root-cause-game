//! Air in the light (feature `p8-atmosphere`): dust motes that drift and
//! twinkle where the torch or a fire lights the floor, air that ripples
//! above fire, and embers that rise from it and die. Nothing moves in the
//! dark.
//!
//! Everything here is a function of the effect clock and where the light
//! is, so the same moment looks the same twice. The view runs it locally
//! only: never over SSH and never under still motion.

use crate::floors::mix;
use crate::pixels::{Canvas, Rgb};

/// A light that the air shows in: its middle in pixels, how far it reaches
/// in pixels, whether it is a fire, and a key from its tile on the map, so
/// its motes stay put when the board scrolls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// Middle, in pixels.
    pub x: f32,
    /// Middle, in pixels.
    pub y: f32,
    /// Reach, in pixels.
    pub radius: f32,
    /// A fire: ripples and embers too.
    pub fire: bool,
    /// From the light's tile on the map.
    pub key: u64,
}

/// Motes round the torch.
const TORCH_MOTES: u64 = 10;
/// Motes round a fire.
const FIRE_MOTES: u64 = 6;
/// Embers a fire has in the air at once.
const EMBERS: u64 = 3;
/// How long an ember lives, in milliseconds.
const EMBER_MS: u64 = 1_100;
/// Pixels an ember rises in its life.
const EMBER_RISE: f32 = 11.0;

/// A mote's warm glint.
const MOTE: Rgb = Rgb::new(1.0, 0.92, 0.72);
/// An ember's orange.
const EMBER: Rgb = Rgb::new(1.0, 0.5, 0.12);

/// A triangle wave: 0 at 0, 1 at a half period, 0 again at a whole.
#[allow(clippy::cast_precision_loss)]
fn tri(t: u64, period: u64) -> f32 {
    let p = period.max(1);
    let x = (t % p) as f32 / p as f32;
    1.0 - (2.0 * x - 1.0).abs()
}

/// A number from 0 to 1 from `h`.
#[allow(clippy::cast_precision_loss)]
fn unit(h: u64) -> f32 {
    (mix(h) >> 40) as f32 / (1u64 << 24) as f32
}

/// Adds the air of `lights` at `ms` on the effect clock; `lit(x, y)` says
/// whether a pixel is on a tile in sight, where the air may show.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn paint(canvas: &mut Canvas, lights: &[Light], ms: u64, lit: impl Fn(usize, usize) -> bool) {
    let put = |canvas: &mut Canvas, x: f32, y: f32, color: Rgb, alpha: f32| {
        if x < 0.0 || y < 0.0 {
            return;
        }
        let (x, y) = (x as usize, y as usize);
        if alpha > 0.0 && lit(x, y) {
            let old = canvas.get(x, y);
            canvas.set(x, y, old.mix(color, alpha.min(1.0)));
        }
    };
    for light in lights {
        // Ripples first, so the motes and embers stay sharp.
        if light.fire {
            ripple(canvas, light, ms, &lit);
        }
        let motes = if light.fire { FIRE_MOTES } else { TORCH_MOTES };
        for k in 0..motes {
            let h = light.key ^ (k << 20) ^ 0xD057;
            // A place in the light, a slow loop round it and a twinkle.
            let (a, r) = (unit(h), unit(h ^ 1).sqrt() * light.radius * 0.9);
            let (ux, uy) = (
                tri((a * 1000.0) as u64, 1000) * 2.0 - 1.0,
                tri((a * 1000.0) as u64 + 250, 1000) * 2.0 - 1.0,
            );
            let drift = 5_000 + (unit(h ^ 2) * 4_000.0) as u64;
            let off = (unit(h ^ 3) * drift as f32) as u64;
            let x = light.x + ux * r + (tri(ms + off, drift) - 0.5) * 4.0;
            let y = light.y + uy * r - tri(ms + off / 2, drift * 2) * 3.0;
            let d = ((x - light.x).powi(2) + (y - light.y).powi(2)).sqrt();
            let fade = (1.0 - d / light.radius).max(0.0);
            let twinkle = tri(ms + (unit(h ^ 4) * 1_400.0) as u64, 1_400);
            put(canvas, x, y, MOTE, 0.55 * fade * twinkle * twinkle);
        }
        if light.fire {
            for k in 0..EMBERS {
                let h = light.key ^ (k << 24) ^ 0xE3B;
                let age = (ms + k * EMBER_MS / EMBERS + (unit(h) * 300.0) as u64) % EMBER_MS;
                let t = age as f32 / EMBER_MS as f32;
                let sway = (tri(ms + (unit(h ^ 1) * 700.0) as u64, 700) - 0.5) * 2.0;
                let x = light.x + (unit(h ^ 2) - 0.5) * 4.0 + sway;
                let y = light.y - 1.0 - t * EMBER_RISE;
                put(canvas, x, y, EMBER * 1.2, 0.95 * (1.0 - t));
            }
        }
    }
}

/// The air above a fire wavers: rows of pixels over it shift a pixel
/// either way, in a slow ripple that climbs.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn ripple(canvas: &mut Canvas, light: &Light, ms: u64, lit: &impl Fn(usize, usize) -> bool) {
    let half = (light.radius * 0.6).max(2.0);
    let (x0, x1) = (
        (light.x - half).max(0.0) as usize,
        (light.x + half) as usize,
    );
    let (y0, y1) = (
        (light.y - light.radius).max(0.0) as usize,
        light.y.max(0.0) as usize,
    );
    let width = canvas.width();
    for y in y0..y1.min(canvas.height()) {
        let phase = ms / 70 + (y as u64) * 2 + light.key;
        let dx = match phase % 8 {
            0 | 1 => -1,
            4 | 5 => 1,
            _ => 0,
        };
        if dx == 0 {
            continue;
        }
        let row: Vec<Rgb> = (x0..=x1.min(width.saturating_sub(1)))
            .map(|x| canvas.get(x, y))
            .collect();
        for (i, x) in (x0..=x1.min(width.saturating_sub(1))).enumerate() {
            if !lit(x, y) {
                continue;
            }
            let from = i as isize - dx;
            if let Some(c) = usize::try_from(from).ok().and_then(|j| row.get(j)) {
                canvas.set(x, y, *c);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board() -> Canvas {
        let mut c = Canvas::new(64, 40);
        for y in 0..40 {
            for x in 0..64 {
                let v = 0.15 + 0.1 * ((x / 4 + y / 4) % 2) as f32;
                c.set(x, y, Rgb::new(v, v * 0.9, v * 0.8));
            }
        }
        c
    }

    fn changed(a: &Canvas, b: &Canvas) -> Vec<(usize, usize)> {
        (0..a.height())
            .flat_map(|y| (0..a.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| a.get(x, y) != b.get(x, y))
            .collect()
    }

    const TORCH: Light = Light {
        x: 20.0,
        y: 20.0,
        radius: 14.0,
        fire: false,
        key: 5,
    };
    const FIRE: Light = Light {
        x: 46.0,
        y: 26.0,
        radius: 9.0,
        fire: true,
        key: 9,
    };

    #[test]
    fn the_air_moves_in_the_light_only() {
        let draw = |lights: &[Light], ms: u64| {
            let mut c = board();
            paint(&mut c, lights, ms, |_, _| true);
            c
        };
        let a = draw(&[TORCH, FIRE], 400);
        let touched = changed(&board(), &a);
        assert!(!touched.is_empty(), "motes show");
        for &(x, y) in &touched {
            let near = |l: &Light| {
                ((x as f32 - l.x).powi(2) + (y as f32 - l.y).powi(2)).sqrt() <= l.radius + 14.0
            };
            assert!(near(&TORCH) || near(&FIRE), "({x}, {y}) is in the light");
        }
        assert_eq!(a, draw(&[TORCH, FIRE], 400), "the same moment twice");
        assert_ne!(a, draw(&[TORCH, FIRE], 900), "and it moves");
        assert!(
            changed(&board(), &draw(&[], 400)).is_empty(),
            "nothing in the dark"
        );
    }

    #[test]
    fn nothing_shows_where_the_player_cannot_see() {
        let mut c = board();
        paint(&mut c, &[TORCH, FIRE], 400, |_, _| false);
        assert!(changed(&board(), &c).is_empty());
    }

    #[test]
    fn fire_ripples_and_throws_embers() {
        let embers = |ms: u64| {
            let mut c = board();
            paint(&mut c, &[FIRE], ms, |_, _| true);
            changed(&board(), &c)
                .into_iter()
                .filter(|&(x, y)| {
                    let p = c.get(x, y);
                    p.r > 0.5 && p.b < 0.3 * p.r
                })
                .collect::<Vec<_>>()
        };
        let now = embers(100);
        assert!(!now.is_empty(), "embers in the air");
        assert!(now.iter().all(|&(_, y)| y < 26), "above the fire");
        let rippled = (0..8).any(|k| {
            let mut c = board();
            ripple(&mut c, &FIRE, k * 70, &|_, _| true);
            !changed(&board(), &c).is_empty()
        });
        assert!(rippled, "the air over it wavers");
    }
}
