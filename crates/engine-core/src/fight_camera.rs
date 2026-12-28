//! The side camera of `--fighter` mode (spec 007, T-663): follows the
//! fighters, zooming out when they are apart and in when they are close.
//! Presentation only: it reads the simulation and is not part of it.

use rend3::camera::CameraMode;

/// Looking slightly down, so platform tops show.
const PITCH: f32 = 0.12;
/// Half the camera's vertical field of view (45 degrees).
const HALF_FOV: f32 = std::f32::consts::FRAC_PI_8;

/// Space kept around a fighter's feet, in metres: comfortably, and at the
/// very least (its body). [sideways, below, above]
const ROOM: [f32; 3] = [1.1, 0.6, 1.9];
const BODY: [f32; 3] = [0.6, 0.2, 1.3];

/// Closest view: half its height in metres.
const MIN_HALF_HEIGHT: f32 = 2.3;
/// The part of the view fighters are framed in, from the bottom (-1) to
/// the top (1): the match display covers the bottom.
const FRAME_BOTTOM: f32 = -0.62;
const FRAME_TOP: f32 = 0.95;
/// Wider windows show more at the sides, but don't zoom in further.
const WIDEST_ASPECT: f32 = 16.0 / 9.0;

/// How quickly the view closes in on where it should be, per second.
const MOVE_RATE: f32 = 5.0;
const ZOOM_OUT_RATE: f32 = 6.0;
const ZOOM_IN_RATE: f32 = 1.5;
/// Fastest a fighter is followed, in m/s: above the fastest launch (30),
/// so only a respawn is slower than the fighter, and the view glides back.
const FOLLOW_SPEED: f32 = 45.0;

/// The part of the arena the camera shows, `[min, max]`: fighters flying
/// further leave the picture.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub x: [f32; 2],
    pub y: [f32; 2],
}

/// What the camera looks at: the middle, and half the height shown at the
/// fighters' depth.
#[derive(Debug, Clone, Copy, PartialEq)]
struct View {
    x: f32,
    y: f32,
    half_height: f32,
}

#[derive(Debug, Default)]
pub struct FightCamera {
    view: Option<View>,
    /// Where each player is followed (`None`: out of the match).
    followed: Vec<Option<[f32; 2]>>,
}

/// The box around all `points` with `room` around each.
fn bounds(points: &[[f32; 2]], room: [f32; 3]) -> [f32; 4] {
    let mut b = [f32::MAX, f32::MIN, f32::MAX, f32::MIN];
    for [x, y] in points {
        b[0] = b[0].min(x - room[0]);
        b[1] = b[1].max(x + room[0]);
        b[2] = b[2].min(y - room[1]);
        b[3] = b[3].max(y + room[2]);
    }
    b
}

/// The closest view that shows the box.
fn frame([x0, x1, y0, y1]: [f32; 4], aspect: f32) -> View {
    let half_height = ((x1 - x0) / 2.0 / aspect)
        .max((y1 - y0) / (FRAME_TOP - FRAME_BOTTOM))
        .max(MIN_HALF_HEIGHT);
    View {
        x: (x0 + x1) / 2.0,
        y: (y0 + y1) / 2.0 - (FRAME_TOP + FRAME_BOTTOM) / 2.0 * half_height,
        half_height,
    }
}

/// Move and widen `v` as little as needed to show the box.
fn keep_inside(v: View, b: [f32; 4], aspect: f32) -> View {
    let h = v.half_height.max(frame(b, aspect).half_height);
    let w = h * aspect;
    View {
        x: v.x.max(b[1] - w).min(b[0] + w),
        y: v.y.max(b[3] - FRAME_TOP * h).min(b[2] - FRAME_BOTTOM * h),
        half_height: h,
    }
}

fn ease(from: f32, to: f32, rate: f32, dt: f32) -> f32 {
    to + (from - to) * (-rate * dt).exp()
}

impl FightCamera {
    /// Follow the players: `fighters[p]` is player `p`'s position, or
    /// `None` when out of the match. `dt` in seconds; `aspect` is the
    /// window's width over its height.
    pub fn update(
        &mut self,
        fighters: &[Option<[f32; 2]>],
        limits: Limits,
        aspect: f32,
        dt: f32,
    ) -> CameraMode {
        let aspect = if aspect.is_finite() && aspect > 0.0 {
            aspect.min(WIDEST_ASPECT)
        } else {
            1.0 // a minimized window
        };
        self.followed.resize(fighters.len(), None);
        for (seen, at) in self.followed.iter_mut().zip(fighters) {
            *seen = at.map(|[x, y]| {
                let to = [
                    x.clamp(limits.x[0], limits.x[1]),
                    y.clamp(limits.y[0], limits.y[1]),
                ];
                let from = seen.unwrap_or(to);
                let (dx, dy) = (to[0] - from[0], to[1] - from[1]);
                let share = (FOLLOW_SPEED * dt / dx.hypot(dy).max(1e-6)).min(1.0);
                [from[0] + dx * share, from[1] + dy * share]
            });
        }
        let points: Vec<[f32; 2]> = self.followed.iter().flatten().copied().collect();
        if !points.is_empty() {
            let goal = frame(bounds(&points, ROOM), aspect);
            let from = self.view.unwrap_or(goal);
            let zoom = if goal.half_height > from.half_height {
                ZOOM_OUT_RATE
            } else {
                ZOOM_IN_RATE
            };
            let eased = View {
                x: ease(from.x, goal.x, MOVE_RATE, dt),
                y: ease(from.y, goal.y, MOVE_RATE, dt),
                half_height: ease(from.half_height, goal.half_height, zoom, dt),
            };
            self.view = Some(keep_inside(eased, bounds(&points, BODY), aspect));
        }
        let v = self.view.unwrap_or(View {
            x: 0.0,
            y: 1.0,
            half_height: MIN_HALF_HEIGHT,
        });
        CameraMode::orbit(0.0, PITCH, v.half_height / HALF_FOV.tan(), [v.x, v.y, 0.0])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rend3::camera::CameraParams;

    const DT: f32 = 1.0 / 60.0;
    const WIDE: f32 = 16.0 / 9.0;
    const LIMITS: Limits = Limits {
        x: [-9.0, 9.0],
        y: [-4.5, 7.5],
    };

    fn settle(cam: &mut FightCamera, at: &[Option<[f32; 2]>], aspect: f32) -> CameraMode {
        for _ in 0..600 {
            cam.update(at, LIMITS, aspect, DT);
        }
        cam.update(at, LIMITS, aspect, DT)
    }

    /// Where a point at the fighters' depth is on screen: -1..1, up is
    /// positive.
    fn on_screen(mode: &CameraMode, aspect: f32, x: f32, y: f32) -> [f32; 2] {
        let p = CameraParams::from_mode(mode);
        let c =
            p.projection_matrix(aspect) * p.view_matrix() * cgmath::Vector4::new(x, y, 0.0, 1.0);
        [c.x / c.w, -c.y / c.w]
    }

    fn assert_visible(mode: &CameraMode, aspect: f32, [x, y]: [f32; 2]) {
        for (px, py) in [(x - 0.3, y), (x + 0.3, y), (x, y + 1.0)] {
            let [sx, sy] = on_screen(mode, aspect, px, py);
            assert!(
                sx.abs() <= 1.0 && (-0.68..=1.0).contains(&sy),
                "({px}, {py}) is at ({sx:.2}, {sy:.2}), aspect {aspect}"
            );
        }
    }

    fn distance(mode: &CameraMode) -> f32 {
        match mode {
            CameraMode::Orbit { distance, .. } => *distance,
            _ => unreachable!(),
        }
    }

    #[test]
    fn every_fighter_is_in_the_picture_and_clear_of_the_display() {
        let spots = [-9.0, -4.2, 0.0, 3.0, 9.0];
        for aspect in [4.0 / 3.0, WIDE, 21.0 / 9.0, 1.0] {
            for x0 in spots {
                for x1 in spots {
                    for (y0, y1) in [(0.0, 0.0), (-4.5, 7.5), (2.7, -0.8)] {
                        let at = [[x0, y0], [x1, y1]];
                        let mut cam = FightCamera::default();
                        let mode = settle(&mut cam, &at.map(Some), aspect);
                        at.iter().for_each(|p| assert_visible(&mode, aspect, *p));
                    }
                }
            }
        }
    }

    #[test]
    fn it_zooms_out_as_fighters_part_and_in_as_they_meet() {
        let mut cam = FightCamera::default();
        let near = distance(&settle(
            &mut cam,
            &[Some([-0.5, 0.0]), Some([0.5, 0.0])],
            WIDE,
        ));
        let far = distance(&settle(
            &mut cam,
            &[Some([-7.0, 0.0]), Some([7.0, 0.0])],
            WIDE,
        ));
        let again = distance(&settle(
            &mut cam,
            &[Some([-0.5, 0.0]), Some([0.5, 0.0])],
            WIDE,
        ));
        assert!(far > near * 1.5, "{near} to {far}");
        assert!((near - again).abs() < 0.01);
    }

    #[test]
    fn the_fastest_launch_stays_in_the_picture() {
        let mut cam = FightCamera::default();
        settle(&mut cam, &[Some([0.0, 0.0]), Some([0.5, 0.0])], WIDE);
        for n in 1..=17 {
            let p = [0.5 + 0.5 * n as f32, 0.2 * n as f32]; // 30 m/s sideways
            let mode = cam.update(&[Some([0.0, 0.0]), Some(p)], LIMITS, WIDE, DT);
            assert_visible(&mode, WIDE, p);
            assert_visible(&mode, WIDE, [0.0, 0.0]);
        }
    }

    #[test]
    fn a_knocked_out_fighter_leaves_the_picture() {
        let mut cam = FightCamera::default();
        let mode = settle(&mut cam, &[Some([0.0, 0.0]), Some([10.0, 0.0])], WIDE);
        assert!(on_screen(&mode, WIDE, 10.0, 0.5)[0] > 0.95);
        let mode = settle(&mut cam, &[Some([0.0, 0.0]), Some([40.0, 0.0])], WIDE);
        assert!(on_screen(&mode, WIDE, 40.0, 0.5)[0] > 1.0);
    }

    #[test]
    fn a_respawn_glides_instead_of_jumping() {
        let mut cam = FightCamera::default();
        let here = Some([-2.0, 0.0]);
        let eye = |m: &CameraMode| m.compute_view().0;
        let mut last = eye(&settle(&mut cam, &[here, Some([9.0, -4.5])], WIDE));
        for _ in 0..240 {
            let now = eye(&cam.update(&[here, Some([2.0, 0.0])], LIMITS, WIDE, DT));
            let moved = (0..3)
                .map(|i| (now[i] - last[i]).powi(2))
                .sum::<f32>()
                .sqrt();
            assert!(moved < 0.8, "jumped {moved} m in a frame");
            last = now;
        }
    }

    #[test]
    fn players_who_are_out_are_ignored() {
        let mut cam = FightCamera::default();
        let both = distance(&settle(
            &mut cam,
            &[Some([-3.0, 0.0]), Some([8.0, 0.0])],
            WIDE,
        ));
        let winner = settle(&mut cam, &[Some([-3.0, 0.0]), None], WIDE);
        assert!(distance(&winner) < both);
        assert_visible(&winner, WIDE, [-3.0, 0.0]);
        // Nobody left, or a minimized window: it stays where it was.
        let still = cam.update(&[None, None], LIMITS, f32::NAN, DT);
        assert_eq!(distance(&still), distance(&winner));
    }

    #[test]
    fn the_platform_does_not_hide_a_fighter_hanging_on_a_ledge() {
        // Straight lines from the camera past the edge at the fighters'
        // depth must clear the platform's front corners.
        let stage = fighter_sim::default_stage();
        let edge = stage.platforms[0].rect.max().x.to_f32();
        let mesh = crate::fighter_mode::platform_mesh(&stage);
        for aspect in [4.0 / 3.0, WIDE] {
            for other in [-9.0, -4.2, 0.0, 3.0, 9.0] {
                let at = [Some([edge + 0.2, -0.8]), Some([other, 0.0])];
                let mode = settle(&mut FightCamera::default(), &at, aspect);
                let eye = mode.compute_view().0;
                for v in &mesh.vertices {
                    let [x, y, z] = v.position;
                    let line = edge + (eye[0] - edge) * z / eye[2];
                    if y <= 0.0 && z > 0.0 {
                        assert!(x < line, "x {x} over {line}, other at {other}");
                    }
                }
            }
        }
    }
}
