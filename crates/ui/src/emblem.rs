//! The title's emblem: roots wound round a red core, raymarched in pixels.
//!
//! A small signed-distance scene (a sphere and a few tapering roots made of
//! capsules) seen by a camera that circles it slowly. Only sums, products,
//! divisions and square roots, which every machine rounds the same way, so
//! a frame is the same picture everywhere; the angle's sine and cosine come
//! from a polynomial for the same reason.

use std::cell::RefCell;

use crate::pixels::{Canvas, Rgb};

/// A point or a direction in the scene.
#[derive(Clone, Copy, Debug, PartialEq)]
struct V3 {
    x: f32,
    y: f32,
    z: f32,
}

impl V3 {
    const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    fn mul(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k, self.z * k)
    }
    fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    fn unit(self) -> Self {
        self.mul(1.0 / self.len().max(1e-6))
    }
}

/// Sine and cosine of `a` (radians) from a polynomial: good to about 1e-4,
/// and the same on every machine.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn sin_cos(a: f32) -> (f32, f32) {
    let tau = std::f32::consts::TAU;
    let pi = std::f32::consts::PI;
    // Into -pi..pi.
    let mut a = a - tau * ((a + pi) / tau).floor();
    let mut sign = 1.0;
    // Into -pi/2..pi/2, where the series is good.
    if a > pi / 2.0 {
        a = pi - a;
        sign = -1.0;
    } else if a < -pi / 2.0 {
        a = -pi - a;
        sign = -1.0;
    }
    let a2 = a * a;
    let s = a * (1.0 - a2 / 6.0 * (1.0 - a2 / 20.0 * (1.0 - a2 / 42.0 * (1.0 - a2 / 72.0))));
    let c = 1.0 - a2 / 2.0 * (1.0 - a2 / 12.0 * (1.0 - a2 / 30.0 * (1.0 - a2 / 56.0)));
    (s, c * sign)
}

/// How many roots wind round the core.
const ROOTS: usize = 6;
/// How many capsules each root is made of.
const JOINTS: usize = 6;
/// The core's radius.
const CORE: f32 = 0.5;

/// One root: its joints and the radius at each.
struct Root {
    points: [V3; JOINTS + 1],
    radii: [f32; JOINTS + 1],
    /// A sphere round the whole root, to skip it when far.
    center: V3,
    reach: f32,
}

/// The roots: they leave the core's surface, twist round it and taper out,
/// half reaching down and half up and over.
#[allow(clippy::cast_precision_loss)]
fn roots() -> Vec<Root> {
    (0..ROOTS)
        .map(|i| {
            let base = std::f32::consts::TAU * i as f32 / ROOTS as f32;
            let down = i % 2 == 0;
            let mut points = [V3::new(0.0, 0.0, 0.0); JOINTS + 1];
            let mut radii = [0.0; JOINTS + 1];
            for k in 0..=JOINTS {
                let s = k as f32 / JOINTS as f32;
                let r = CORE * 0.9 + 0.85 * s;
                let (sa, ca) = sin_cos(base + 1.6 * s);
                let (sw, _) = sin_cos(3.0 * s + i as f32);
                let y = if down {
                    0.1 - 1.25 * s * s + 0.12 * sw
                } else {
                    0.2 + 0.9 * s - 1.1 * s * s + 0.1 * sw
                };
                points[k] = V3::new(r * ca, y, r * sa);
                radii[k] = 0.13 * (1.0 - s) + 0.025;
            }
            let center = points[JOINTS / 2];
            let reach = points
                .iter()
                .map(|p| p.sub(center).len())
                .fold(0.0, f32::max)
                + 0.2;
            Root {
                points,
                radii,
                center,
                reach,
            }
        })
        .collect()
}

/// Distance from `p` to the segment `a`..`b` with radii `ra`..`rb`.
fn capsule(p: V3, a: V3, b: V3, ra: f32, rb: f32) -> f32 {
    let (pa, ba) = (p.sub(a), b.sub(a));
    let h = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
    pa.sub(ba.mul(h)).len() - (ra + (rb - ra) * h)
}

/// What the ray hit.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    Core,
    Root,
}

/// The distance from `p` to the scene, and what is nearest.
fn scene(p: V3, roots: &[Root]) -> (f32, Hit) {
    let mut best = (p.len() - CORE, Hit::Core);
    for root in roots {
        // Far from the whole root: its bounding sphere is close enough.
        let bound = p.sub(root.center).len() - root.reach;
        if bound > best.0 {
            continue;
        }
        for k in 0..JOINTS {
            let d = capsule(
                p,
                root.points[k],
                root.points[k + 1],
                root.radii[k],
                root.radii[k + 1],
            );
            // A smooth union, so roots grow out of the core and each other.
            let blend = 0.12;
            let h = (0.5 + 0.5 * (d - best.0) / blend).clamp(0.0, 1.0);
            let joined = d + (best.0 - d) * h - blend * h * (1.0 - h);
            let hit = if d < best.0 { Hit::Root } else { best.1 };
            best = (joined, hit);
        }
    }
    best
}

/// The emblem `width` by `height` pixels, the camera `turn` radians round.
#[allow(clippy::cast_precision_loss)]
fn draw(width: usize, height: usize, turn: f32) -> Canvas {
    let roots = roots();
    let mut canvas = Canvas::new(width, height);
    let (s, c) = sin_cos(turn);
    let eye = V3::new(3.2 * s, 0.6, -3.2 * c);
    let forward = V3::new(0.0, 0.05, 0.0).sub(eye).unit();
    let right = V3::new(c, 0.0, s);
    let up = V3::new(
        right.y * forward.z - right.z * forward.y,
        right.z * forward.x - right.x * forward.z,
        right.x * forward.y - right.y * forward.x,
    );
    let light = V3::new(-0.5, 0.8, -0.4).unit();
    let core_color = Rgb::new(1.0, 0.12, 0.1);
    let bark = Rgb::new(0.32, 0.18, 0.3);
    // Pixels are square: the shorter side spans the view.
    let span = width.min(height) as f32;
    for py in 0..height {
        for px in 0..width {
            let u = (px as f32 + 0.5 - width as f32 / 2.0) / span * 0.95;
            let v = (height as f32 / 2.0 - py as f32 - 0.5) / span * 0.95;
            let dir = forward.add(right.mul(u)).add(up.mul(v)).unit();
            let mut t = 1.6;
            let mut glow: f32 = 0.0;
            let mut hit = None;
            for _ in 0..44 {
                let p = eye.add(dir.mul(t));
                let (d, what) = scene(p, &roots);
                // Light from the core gathers along the ray as it passes.
                let to_core = p.len() - CORE;
                glow += 0.012 / (0.02 + to_core * to_core);
                if d < 0.004 {
                    hit = Some((p, what));
                    break;
                }
                t += d * 0.9;
                if t > 6.0 {
                    break;
                }
            }
            let color = match hit {
                Some((p, what)) => {
                    let e = 0.003;
                    let n = V3::new(
                        scene(p.add(V3::new(e, 0.0, 0.0)), &roots).0
                            - scene(p.sub(V3::new(e, 0.0, 0.0)), &roots).0,
                        scene(p.add(V3::new(0.0, e, 0.0)), &roots).0
                            - scene(p.sub(V3::new(0.0, e, 0.0)), &roots).0,
                        scene(p.add(V3::new(0.0, 0.0, e)), &roots).0
                            - scene(p.sub(V3::new(0.0, 0.0, e)), &roots).0,
                    )
                    .unit();
                    let diffuse = n.dot(light).max(0.0);
                    let rim = (1.0 + n.dot(dir)).max(0.0);
                    match what {
                        Hit::Core => {
                            // Hot in the middle, darker at the edge.
                            let face = (-n.dot(dir)).max(0.0);
                            core_color * (0.5 + 0.9 * face)
                                + Rgb::new(0.5, 0.25, 0.1) * face.powi(6)
                        }
                        Hit::Root => {
                            // Lit by the key light, and red from the core
                            // on the side that faces it.
                            let from_core = n.dot(p.mul(-1.0).unit()).max(0.0);
                            let near = 1.0 / (1.0 + p.len() * p.len() * 1.5);
                            bark * (0.25 + 0.9 * diffuse)
                                + core_color * (1.2 * from_core * near)
                                + Rgb::new(0.5, 0.3, 0.6) * (0.35 * rim * rim * rim)
                        }
                    }
                }
                None => Rgb::new(0.02, 0.015, 0.03),
            };
            canvas.set(px, py, color + core_color * (glow.min(1.6) * 0.18));
        }
    }
    canvas
}

/// A drawn emblem and the size and step it was drawn for.
type Drawn = ((usize, usize, u64), Canvas);

thread_local! {
    /// The last emblem drawn: the title redraws every frame, the emblem
    /// only when its size or angle changes.
    static LAST: RefCell<Option<Drawn>> = const { RefCell::new(None) };
}

/// The emblem `width` by `height` pixels on `step` of its slow turn (a
/// little under a degree and a half a step; 0 is still).
#[allow(clippy::cast_precision_loss)]
pub fn emblem(width: usize, height: usize, step: u64) -> Canvas {
    let key = (width, height, step);
    LAST.with(|last| {
        if let Some((k, canvas)) = last.borrow().as_ref()
            && *k == key
        {
            return canvas.clone();
        }
        let turn = 0.6 + (step % 256) as f32 * std::f32::consts::TAU / 256.0;
        let canvas = draw(width, height, turn);
        *last.borrow_mut() = Some((key, canvas.clone()));
        canvas
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sine_and_cosine_are_close() {
        for i in -40..40 {
            let a = i as f32 * 0.37;
            let (s, c) = sin_cos(a);
            assert!((s - a.sin()).abs() < 2e-4, "sin {a}");
            assert!((c - a.cos()).abs() < 2e-4, "cos {a}");
        }
    }

    #[test]
    fn the_core_glows_red_in_the_middle_and_roots_show_round_it() {
        let canvas = emblem(48, 48, 0);
        let core = (0..48)
            .flat_map(|y| (0..48).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let c = canvas.get(x, y);
                c.r > 0.8 && c.r > c.g * 2.0
            })
            .count();
        assert!(core > 30, "red core: {core}");
        // Something that isn't background or core: a root.
        let roots = (0..48)
            .flat_map(|y| (0..48).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let c = canvas.get(x, y);
                c.b > c.g && c.b > 0.12 && c.r < 0.9
            })
            .count();
        assert!(roots > 40, "roots: {roots}");
        // The same step draws the same picture, another step another.
        assert_eq!(emblem(48, 48, 0), canvas);
        assert_ne!(emblem(48, 48, 20), canvas);
    }
}
