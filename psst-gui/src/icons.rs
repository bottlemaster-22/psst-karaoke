//! Icons drawn as vectors on a 24-unit grid, so they stay sharp at any scale and cost no
//! texture memory.

use std::f32::consts::{PI, TAU};

use egui::{
    epaint::{Mesh, PathShape, PathStroke},
    Color32, Painter, Pos2, Rect, Shape, Stroke,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Back,
    Forward,
    Search,
    Settings,
    Minimize,
    Maximize,
    Restore,
    Close,
    Play,
    Pause,
    Next,
    Previous,
    Shuffle,
    Repeat,
    RepeatOne,
    Lyrics,
    Queue,
    Volume,
    VolumeLow,
    Muted,
    Heart,
    HeartFilled,
    Pin,
    Plus,
    Check,
    ChevronDown,
    ChevronRight,
    Sparkle,
    Folder,
    Trash,
    Clock,
    Disc,
    User,
    Shrink,
    Refresh,
    Link,
    Wave,
    Radio,
    Moon,
    MoonFilled,
}

/// Maps the 24-unit icon grid into `rect`.
struct Grid {
    origin: Pos2,
    unit: f32,
}

impl Grid {
    fn new(rect: Rect) -> Self {
        let side = rect.width().min(rect.height());
        Self {
            origin: rect.center() - egui::vec2(side, side) * 0.5,
            unit: side / 24.0,
        }
    }

    fn p(&self, x: f32, y: f32) -> Pos2 {
        self.origin + egui::vec2(x * self.unit, y * self.unit)
    }

    fn len(&self, v: f32) -> f32 {
        v * self.unit
    }
}

pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let g = Grid::new(rect);
    let w = (g.len(1.6)).max(1.0);
    let stroke = Stroke::new(w, color);
    let line = |points: &[(f32, f32)]| {
        let points: Vec<Pos2> = points.iter().map(|&(x, y)| g.p(x, y)).collect();
        painter.add(Shape::line(points, stroke));
    };
    let closed = |points: &[(f32, f32)]| {
        let points: Vec<Pos2> = points.iter().map(|&(x, y)| g.p(x, y)).collect();
        painter.add(Shape::closed_line(points, stroke));
    };
    let fill = |points: &[(f32, f32)]| {
        let points: Vec<Pos2> = points.iter().map(|&(x, y)| g.p(x, y)).collect();
        painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
    };
    match icon {
        Icon::Back => line(&[(14.5, 6.0), (8.5, 12.0), (14.5, 18.0)]),
        Icon::Forward => line(&[(9.5, 6.0), (15.5, 12.0), (9.5, 18.0)]),
        Icon::ChevronDown => line(&[(6.5, 9.5), (12.0, 15.0), (17.5, 9.5)]),
        Icon::ChevronRight => line(&[(10.0, 6.5), (15.5, 12.0), (10.0, 17.5)]),
        Icon::Search => {
            painter.circle_stroke(g.p(10.5, 10.5), g.len(5.5), stroke);
            line(&[(14.6, 14.6), (19.5, 19.5)]);
        }
        Icon::Settings => {
            for (y, knob) in [(7.0, 15.5), (12.0, 8.5), (17.0, 13.0)] {
                line(&[(4.5, y), (19.5, y)]);
                painter.circle_filled(g.p(knob, y), g.len(2.2), color);
            }
        }
        Icon::Minimize => line(&[(7.0, 12.0), (17.0, 12.0)]),
        Icon::Maximize => closed(&[(7.0, 7.0), (17.0, 7.0), (17.0, 17.0), (7.0, 17.0)]),
        Icon::Restore => {
            closed(&[(7.0, 9.5), (14.5, 9.5), (14.5, 17.0), (7.0, 17.0)]);
            line(&[
                (9.5, 9.5),
                (9.5, 7.0),
                (17.0, 7.0),
                (17.0, 14.5),
                (14.5, 14.5),
            ]);
        }
        Icon::Close => {
            line(&[(7.0, 7.0), (17.0, 17.0)]);
            line(&[(17.0, 7.0), (7.0, 17.0)]);
        }
        Icon::Play => fill(&[(8.0, 5.0), (19.0, 12.0), (8.0, 19.0)]),
        Icon::Pause => {
            painter.rect_filled(
                Rect::from_min_max(g.p(7.0, 5.5), g.p(10.2, 18.5)),
                g.len(1.0),
                color,
            );
            painter.rect_filled(
                Rect::from_min_max(g.p(13.8, 5.5), g.p(17.0, 18.5)),
                g.len(1.0),
                color,
            );
        }
        Icon::Next => {
            fill(&[(6.0, 6.0), (15.5, 12.0), (6.0, 18.0)]);
            painter.rect_filled(
                Rect::from_min_max(g.p(16.0, 6.0), g.p(18.2, 18.0)),
                g.len(0.6),
                color,
            );
        }
        Icon::Previous => {
            fill(&[(18.0, 6.0), (8.5, 12.0), (18.0, 18.0)]);
            painter.rect_filled(
                Rect::from_min_max(g.p(5.8, 6.0), g.p(8.0, 18.0)),
                g.len(0.6),
                color,
            );
        }
        Icon::Shuffle => {
            line(&[(4.0, 7.5), (8.0, 7.5), (16.0, 16.5), (19.5, 16.5)]);
            line(&[(4.0, 16.5), (8.0, 16.5), (10.6, 13.5)]);
            line(&[(13.4, 10.5), (16.0, 7.5), (19.5, 7.5)]);
            line(&[(17.5, 5.5), (19.8, 7.5), (17.5, 9.5)]);
            line(&[(17.5, 14.5), (19.8, 16.5), (17.5, 18.5)]);
        }
        Icon::Repeat | Icon::RepeatOne => {
            line(&[(5.0, 13.0), (5.0, 8.0), (18.5, 8.0)]);
            line(&[(16.5, 5.8), (18.8, 8.0), (16.5, 10.2)]);
            line(&[(19.0, 11.0), (19.0, 16.0), (5.5, 16.0)]);
            line(&[(7.5, 13.8), (5.2, 16.0), (7.5, 18.2)]);
            if icon == Icon::RepeatOne {
                painter.circle_filled(g.p(12.0, 12.0), g.len(2.6), color);
            }
        }
        Icon::Lyrics => {
            line(&[(4.5, 7.0), (19.5, 7.0)]);
            painter.add(Shape::line(
                vec![g.p(4.5, 12.0), g.p(15.5, 12.0)],
                Stroke::new(w * 1.8, color),
            ));
            line(&[(4.5, 17.0), (12.5, 17.0)]);
        }
        Icon::Queue => {
            line(&[(4.5, 6.5), (19.5, 6.5)]);
            line(&[(4.5, 11.5), (19.5, 11.5)]);
            line(&[(4.5, 16.5), (11.5, 16.5)]);
            fill(&[(14.5, 14.0), (19.5, 17.0), (14.5, 20.0)]);
        }
        Icon::Volume | Icon::VolumeLow | Icon::Muted => {
            fill(&[
                (4.0, 9.5),
                (8.0, 9.5),
                (12.5, 5.5),
                (12.5, 18.5),
                (8.0, 14.5),
                (4.0, 14.5),
            ]);
            match icon {
                Icon::Muted => {
                    line(&[(15.5, 9.5), (20.5, 14.5)]);
                    line(&[(20.5, 9.5), (15.5, 14.5)]);
                }
                _ => {
                    arc(painter, &g, (12.5, 12.0), 3.6, -0.9, 0.9, stroke);
                    if icon == Icon::Volume {
                        arc(painter, &g, (12.5, 12.0), 7.0, -0.95, 0.95, stroke);
                    }
                }
            }
        }
        Icon::Heart | Icon::HeartFilled => {
            if icon == Icon::HeartFilled {
                fill_star(painter, g.p(12.0, 12.0), &heart(&g, 0.0), color);
            } else {
                outline(painter, &heart(&g, 0.6), w, color);
            }
        }
        Icon::Pin => {
            closed(&[
                (9.0, 4.5),
                (15.0, 4.5),
                (14.0, 10.5),
                (17.0, 14.0),
                (7.0, 14.0),
                (10.0, 10.5),
            ]);
            line(&[(12.0, 14.0), (12.0, 20.0)]);
        }
        Icon::Plus => {
            line(&[(12.0, 5.5), (12.0, 18.5)]);
            line(&[(5.5, 12.0), (18.5, 12.0)]);
        }
        Icon::Check => line(&[(5.5, 12.5), (10.0, 17.0), (18.5, 7.5)]),
        Icon::Sparkle => {
            // Astroids: four points joined by inward curves, so it reads as a glint and
            // not a plus.
            let star = |cx: f32, cy: f32, r: f32| {
                let pts: Vec<Pos2> = (0..32)
                    .map(|i| {
                        let t = i as f32 / 32.0 * TAU - PI / 2.0;
                        g.p(cx + r * t.cos().powi(3), cy + r * t.sin().powi(3))
                    })
                    .collect();
                fill_star(painter, g.p(cx, cy), &pts, color);
            };
            star(10.5, 13.0, 7.5);
            star(18.0, 6.0, 3.2);
        }
        Icon::Folder => closed(&[
            (4.0, 7.0),
            (9.5, 7.0),
            (11.0, 9.0),
            (20.0, 9.0),
            (20.0, 18.5),
            (4.0, 18.5),
        ]),
        Icon::Trash => {
            line(&[(4.5, 7.0), (19.5, 7.0)]);
            line(&[(9.5, 7.0), (9.5, 4.8), (14.5, 4.8), (14.5, 7.0)]);
            closed(&[(6.5, 7.0), (17.5, 7.0), (16.5, 19.5), (7.5, 19.5)]);
        }
        Icon::Clock => {
            painter.circle_stroke(g.p(12.0, 12.0), g.len(8.0), stroke);
            line(&[(12.0, 7.5), (12.0, 12.0), (15.0, 14.0)]);
        }
        Icon::Disc => {
            painter.circle_stroke(g.p(12.0, 12.0), g.len(8.0), stroke);
            painter.circle_filled(g.p(12.0, 12.0), g.len(2.0), color);
        }
        Icon::User => {
            painter.circle_stroke(g.p(12.0, 8.5), g.len(3.6), stroke);
            arc(
                painter,
                &g,
                (12.0, 21.0),
                7.5,
                PI + 0.35,
                TAU - 0.35,
                stroke,
            );
        }
        Icon::Shrink => line(&[(6.5, 9.5), (12.0, 15.0), (17.5, 9.5)]),
        Icon::Refresh => {
            arc(
                painter,
                &g,
                (12.0, 12.0),
                7.0,
                -PI * 0.15,
                PI * 1.45,
                stroke,
            );
            line(&[(19.5, 4.5), (19.0, 9.6), (14.2, 8.4)]);
        }
        Icon::Link => {
            line(&[(13.0, 5.0), (19.0, 5.0), (19.0, 11.0)]);
            line(&[(19.0, 5.0), (11.0, 13.0)]);
            line(&[
                (16.0, 14.0),
                (16.0, 19.0),
                (5.0, 19.0),
                (5.0, 8.0),
                (10.0, 8.0),
            ]);
        }
        Icon::Radio => {
            painter.circle_filled(g.p(12.0, 12.0), g.len(1.9), color);
            use std::f32::consts::FRAC_PI_4 as Q;
            for r in [4.6, 8.2] {
                arc(painter, &g, (12.0, 12.0), r, -Q, Q, stroke);
                arc(painter, &g, (12.0, 12.0), r, 3.0 * Q, 5.0 * Q, stroke);
            }
        }
        Icon::Wave => {
            let heights = [4.0, 9.0, 13.0, 7.0, 11.0, 5.0];
            for (i, h) in heights.iter().enumerate() {
                let x = 5.0 + i as f32 * 2.8;
                line(&[(x, 12.0 - h * 0.5), (x, 12.0 + h * 0.5)]);
            }
        }
        Icon::Moon | Icon::MoonFilled => {
            let (disc, bite) = moon(&g);
            if icon == Icon::MoonFilled {
                let mut mesh = Mesh::default();
                for p in disc.iter().zip(&bite).flat_map(|(a, b)| [a, b]) {
                    mesh.colored_vertex(*p, color);
                }
                for i in (0..disc.len() as u32 * 2 - 2).step_by(2) {
                    mesh.add_triangle(i, i + 1, i + 2);
                    mesh.add_triangle(i + 1, i + 3, i + 2);
                }
                painter.add(Shape::mesh(mesh));
            }
            let back = bite.iter().rev().skip(1).take(bite.len() - 2);
            let edge: Vec<Pos2> = disc.iter().chain(back).copied().collect();
            outline(painter, &edge, w, color);
        }
    }
}

/// A crescent: the round of the moon clockwise from its upper tip to its lower one, and the
/// round bitten out of it, the same way.
fn moon(g: &Grid) -> (Vec<Pos2>, Vec<Pos2>) {
    const STEPS: usize = 22;
    // Both rounds stand on a line that runs up to the right, this far apart.
    let (r, bite, apart) = (7.7_f32, 6.5_f32, 6.0_f32);
    let (x, y) = (11.3, 12.7);
    let axis = -PI * 0.25;
    // How far off that line they meet, seen from the middle of each.
    let a = ((apart * apart + r * r - bite * bite) / (2.0 * apart * r)).acos();
    let b = ((apart * apart + bite * bite - r * r) / (2.0 * apart * bite)).acos();
    let along = |x: f32, y: f32, r: f32, from: f32, to: f32| {
        (0..=STEPS)
            .map(|i| {
                let at = from + (to - from) * i as f32 / STEPS as f32;
                g.p(x + r * at.cos(), y + r * at.sin())
            })
            .collect()
    };
    (
        along(x, y, r, axis + a, axis + TAU - a),
        along(
            x + apart * axis.cos(),
            y + apart * axis.sin(),
            bite,
            axis + PI - b,
            axis + PI + b,
        ),
    )
}

fn arc(painter: &Painter, g: &Grid, c: (f32, f32), r: f32, from: f32, to: f32, stroke: Stroke) {
    let steps = 18;
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = from + (to - from) * i as f32 / steps as f32;
            g.p(c.0 + a.cos() * r, c.1 + a.sin() * r)
        })
        .collect();
    painter.add(Shape::Path(PathShape {
        points,
        closed: false,
        fill: Color32::TRANSPARENT,
        stroke: PathStroke::new(stroke.width, stroke.color),
    }));
}

/// A heart, clockwise from its notch: two round lobes running straight into a rounded tip.
/// `inset` draws it that much smaller, for an outline to sit on.
fn heart(g: &Grid, inset: f32) -> Vec<Pos2> {
    const REACH: f32 = 4.35;
    const TOP: f32 = 9.0;
    let r = 4.85 - inset;
    let tip = 20.6 - inset * 1.4;
    // Where the lobes meet, and where each lets go of its circle toward the tip.
    let notch = PI + ((r * r - REACH * REACH).max(0.04).sqrt() / REACH).atan();
    let away = (tip - TOP).atan2(-REACH);
    let distance = REACH.hypot(tip - TOP);
    let leave = away - (r / distance).acos() + TAU;
    let mut right: Vec<(f32, f32)> = (0..=18)
        .map(|i| {
            let a = notch + (leave - notch) * i as f32 / 18.0;
            (REACH + r * a.cos(), TOP + r * a.sin())
        })
        .collect();
    right[0].0 = 0.0;
    // The tip, rounded.
    let round = 1.3;
    let slope = leave - TAU;
    let middle = tip - round / slope.sin();
    for i in 0..=4 {
        let a = slope + (PI * 0.5 - slope) * i as f32 / 4.0;
        right.push((round * a.cos(), middle + round * a.sin()));
    }
    let left = right.iter().rev().skip(1).take(right.len() - 2);
    let all = right.iter().map(|&(x, y)| (x, y)).chain(left.map(|&(x, y)| (-x, y)));
    all.map(|(x, y)| g.p(12.0 + x, y)).collect()
}

/// The way out of a closed clockwise outline at each of its points. Where it turns sharply
/// the way out is a little longer, but never a spike.
fn outward(points: &[Pos2]) -> Vec<egui::Vec2> {
    let n = points.len();
    let side = |i: usize| {
        let d = points[(i + 1) % n] - points[i % n];
        egui::vec2(d.y, -d.x).normalized()
    };
    (0..n)
        .map(|i| {
            let (a, b) = (side(i + n - 1), side(i));
            let middle = (a + b).normalized();
            middle / middle.dot(a).max(0.7)
        })
        .collect()
}

/// Fills a polygon that is star-shaped around `center` (a heart, a star) as a fan with a soft
/// edge. The points go clockwise.
pub fn fill_star(painter: &Painter, center: Pos2, points: &[Pos2], color: Color32) {
    let soft = 0.5 / painter.pixels_per_point();
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, color);
    for (p, out) in points.iter().zip(outward(points)) {
        mesh.colored_vertex(*p - out * soft, color);
        mesh.colored_vertex(*p + out * soft, Color32::TRANSPARENT);
    }
    let n = points.len() as u32;
    for i in 0..n {
        let (a, b) = (1 + i * 2, 1 + (i + 1) % n * 2);
        mesh.add_triangle(0, a, b);
        mesh.add_triangle(a, a + 1, b + 1);
        mesh.add_triangle(a, b + 1, b);
    }
    painter.add(Shape::mesh(mesh));
}

/// A closed line `width` points wide along clockwise points, without spikes at its corners.
fn outline(painter: &Painter, points: &[Pos2], width: f32, color: Color32) {
    let soft = 0.5 / painter.pixels_per_point();
    let half = (width * 0.5 - soft).max(0.0);
    let mut mesh = Mesh::default();
    for (p, out) in points.iter().zip(outward(points)) {
        for (at, color) in [
            (half + soft * 2.0, Color32::TRANSPARENT),
            (half, color),
            (-half, color),
            (-half - soft * 2.0, Color32::TRANSPARENT),
        ] {
            mesh.colored_vertex(*p + out * at, color);
        }
    }
    let n = points.len() as u32;
    for i in 0..n {
        let (a, b) = (i * 4, (i + 1) % n * 4);
        for k in 0..3 {
            mesh.add_triangle(a + k, b + k, b + k + 1);
            mesh.add_triangle(a + k, b + k + 1, a + k + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// The four-point mark in the title bar: a stylised sound wave inside a rounded square.
pub fn logo(painter: &Painter, rect: Rect, accent: Color32) {
    let g = Grid::new(rect);
    painter.rect_filled(
        Rect::from_min_max(g.p(1.0, 1.0), g.p(23.0, 23.0)),
        g.len(6.0),
        accent,
    );
    let ink = crate::theme::on(accent);
    let bars = [(7.0, 6.0), (10.3, 10.0), (13.6, 7.5), (16.9, 4.0)];
    for (x, h) in bars {
        painter.add(Shape::line_segment(
            [g.p(x, 12.0 - h * 0.5 - 1.0), g.p(x, 12.0 + h * 0.5 + 1.0)],
            Stroke::new(g.len(2.0), ink),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hearts_have_no_spikes() {
        for size in [14.0, 24.0, 110.0] {
            for inset in [0.0, 0.6] {
                let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(size, size));
                let points = heart(&Grid::new(rect), inset);
                let bounds = Rect::from_points(&points);
                assert!(rect.contains_rect(bounds), "{bounds:?}");
                assert!((bounds.center().x - size * 0.5).abs() < 0.01);
                for (p, out) in points.iter().zip(outward(&points)) {
                    assert!(out.length() < 1.45, "{p:?} {out:?}");
                    let away = (*p - rect.center()).normalized();
                    let notch = (p.x - size * 0.5).abs() < size * 0.06;
                    assert!(notch || away.dot(out) > 0.0, "{p:?} points inward");
                }
            }
        }
    }
}
