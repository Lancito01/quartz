//! The outline of an island: rounded all around, or hanging from an edge of the screen and curving out into it.

use quartz_core::settings::Edge;
use windows::{
    Graphics::{IGeometrySource2D, IGeometrySource2D_Impl},
    UI::Composition::CompositionPath,
    Win32::{
        Foundation::E_NOTIMPL,
        Graphics::Direct2D::{ID2D1Factory, ID2D1Geometry},
        System::WinRT::Graphics::Direct2D::{
            IGeometrySource2DInterop, IGeometrySource2DInterop_Impl,
        },
    },
};
use windows_core::{Interface, Ref, Result, implement};
use windows_numerics::Vector2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// The edge of the screen it hangs from, if it does.
    pub edge: Option<Edge>,
    pub radius: f32,
    /// How far it curves out to each side at that edge.
    pub flare: f32,
    /// Whether its left and right end have curves, or are cut off straight.
    pub curves: [bool; 2],
    /// A point out of a rounded box, towards what it's about.
    pub point: Option<Point>,
}

/// The point of a [`Shape`]. It only fits one width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Where its tip is, from the left.
    pub x: f32,
    pub wide: f32,
    pub tall: f32,
    /// At the bottom, and not the top.
    pub below: bool,
}

/// How many points a corner is made of.
const ARC: usize = 17;
/// Farther away than any bar is wide.
const FAR: f32 = 1e5;

impl Shape {
    pub fn rounded(radius: f32) -> Self {
        Self {
            edge: None,
            radius,
            flare: 0.0,
            curves: [true; 2],
            point: None,
        }
    }

    /// Whether a rounded box is all it takes.
    pub fn is_plain(&self) -> bool {
        self.edge.is_none() && self.point.is_none()
    }

    /// Down the left end, as if the edge were at the top. `out` is how far outside of the shape.
    fn end(&self, curved: bool, height: f32, out: f32) -> Vec<Vector2> {
        let mut points = Vec::new();
        let mut arc = |x: f32, y: f32, radius: f32, from: f32, to: f32| {
            points.extend((0..ARC as u8).map(|i| {
                let angle = (from + (to - from) * f32::from(i) / (ARC - 1) as f32).to_radians();
                Vector2 {
                    X: x + radius.max(0.0) * angle.cos(),
                    Y: y + radius.max(0.0) * angle.sin(),
                }
            }));
        };
        let (flare, radius) = (self.flare, self.radius);
        if curved && self.edge.is_some() && out > 0.0 {
            // Around the tip.
            arc(-flare, 0.0, out, 180.0, 90.0);
        }
        match (curved, self.edge) {
            (true, Some(_)) => arc(-flare, flare, flare - out, -90.0, 0.0),
            (true, None) => arc(radius, radius, radius + out, 270.0, 180.0),
            (false, Some(_)) => arc(-out, 0.0, 0.0, 0.0, 0.0),
            (false, None) => arc(-out, -out, 0.0, 0.0, 0.0),
        }
        if curved {
            arc(radius, height - radius, radius + out, 180.0, 90.0);
        } else {
            arc(-out, height + out, 0.0, 0.0, 0.0);
        }
        points
    }

    fn turned(&self, mut points: Vec<Vector2>, height: f32) -> Vec<Vector2> {
        if self.edge == Some(Edge::Bottom) {
            points
                .iter_mut()
                .for_each(|point| point.Y = height - point.Y);
        }
        points
    }

    /// All around, `out` outside of it, starting and ending at the edge it hangs from.
    pub fn points(&self, width: f32, height: f32, out: f32) -> Vec<Vector2> {
        let mut points = self.end(self.curves[0], height, out);
        let right = self.end(self.curves[1], height, out);
        // As the outline goes: along the bottom to the right, and back along the top.
        let spike = self.point.map(|point| {
            let (half, tall) = (point.wide / 2.0, point.tall);
            let slope = half.hypot(tall);
            let foot = half + out * (slope - half) / tall;
            let (edge, tip, way) = match point.below {
                true => (height + out, height + tall + out * slope / half, -1.0),
                false => (-out, -tall - out * slope / half, 1.0),
            };
            let corners = [(way * foot, edge), (0.0, tip), (-way * foot, edge)];
            corners.map(|(x, y)| Vector2 {
                X: point.x + x,
                Y: y,
            })
        });
        let below = self.point.is_some_and(|point| point.below);
        points.extend(spike.iter().filter(|_| below).flatten());
        points.extend(right.iter().rev().map(|point| Vector2 {
            X: width - point.X,
            Y: point.Y,
        }));
        points.extend(spike.iter().filter(|_| !below).flatten());
        self.turned(points, height)
    }

    /// A line just inside of what's seen of its outline, and how far along it the middle of the side away from the screen's
    /// edge is, from 0 to 1. All around starts and ends in the middle of the side at that edge, which is the bottom if
    /// `below`. One that hangs has no line along the screen: it starts and ends where it leaves that.
    pub fn ring(&self, width: f32, height: f32, inset: f32, below: bool) -> (Vec<Vector2>, f32) {
        let radius = (self.radius.min(height / 2.0) - inset).max(0.0) + inset;
        let shape = Self { radius, ..*self };
        let mut points = shape.points(width, height, -inset);
        for point in &mut points {
            // What hangs is turned already.
            if below && self.edge.is_none() {
                point.Y = height - point.Y;
            }
            point.Y = point.Y.clamp(inset, height - inset);
        }
        if self.edge.is_none() {
            if let (Some(first), Some(last)) = (points.first(), points.last()) {
                let middle = Vector2 {
                    X: (first.X + last.X) / 2.0,
                    Y: (first.Y + last.Y) / 2.0,
                };
                points.insert(0, middle);
                points.push(middle);
            }
            return (points, 0.5);
        }
        // An end that's cut off is at the side of the screen.
        if !self.curves[0] {
            points.drain(..ARC);
        }
        if !self.curves[1] {
            points.truncate(points.len() - ARC);
        }
        let (mut long, mut middle) = (0.0, None);
        for pair in points.windows(2) {
            let (from, to) = (pair[0], pair[1]);
            let step = (to.X - from.X).hypot(to.Y - from.Y);
            let across = from.X <= width / 2.0 && to.X >= width / 2.0 && to.X > from.X;
            if across && middle.is_none() {
                middle = Some(long + step * (width / 2.0 - from.X) / (to.X - from.X));
            }
            long += step;
        }
        let middle = middle.map_or(0.5, |middle| middle / long);
        (points, middle)
    }

    /// Its left end, going on without end to the right, and its right end likewise, which starts at 0. Where the two overlap
    /// is the whole shape at any width.
    pub fn halves(&self, height: f32) -> [Vec<Vector2>; 2] {
        [(0, 1.0), (1, -1.0)].map(|(side, way)| {
            let mut points = self.end(self.curves[side], height, 0.0);
            points.extend([(FAR, height), (FAR, 0.0)].map(|(x, y)| Vector2 { X: x, Y: y }));
            points.iter_mut().for_each(|point| point.X *= way);
            self.turned(points, height)
        })
    }
}

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Path(ID2D1Geometry);

impl IGeometrySource2D_Impl for Path_Impl {}

impl IGeometrySource2DInterop_Impl for Path_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }

    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

pub fn path(geometry: &ID2D1Geometry) -> Result<CompositionPath> {
    let source: IGeometrySource2D = Path(geometry.clone()).into();
    CompositionPath::Create(&source.cast::<IGeometrySource2D>()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(points: &[Vector2]) -> [f32; 4] {
        let of = |of: fn(&Vector2) -> f32, pick: fn(f32, f32) -> f32| {
            points.iter().map(of).reduce(pick).unwrap().round()
        };
        [
            of(|p| p.X, f32::min),
            of(|p| p.Y, f32::min),
            of(|p| p.X, f32::max),
            of(|p| p.Y, f32::max),
        ]
    }

    fn hanging(edge: Edge, curves: [bool; 2]) -> Shape {
        Shape {
            edge: Some(edge),
            radius: 20.0,
            flare: 20.0,
            curves,
            point: None,
        }
    }

    #[test]
    fn it_reaches_out_only_where_it_curves_into_the_edge() {
        let of = |shape: Shape| bounds(&shape.points(100.0, 40.0, 0.0));
        assert_eq!(of(Shape::rounded(20.0)), [0.0, 0.0, 100.0, 40.0]);
        assert_eq!(of(hanging(Edge::Top, [true; 2])), [-20.0, 0.0, 120.0, 40.0]);
        let one = hanging(Edge::Bottom, [false, true]);
        assert_eq!(of(one), [0.0, 0.0, 120.0, 40.0]);
        // The tips are at the edge it hangs from.
        let tip = |edge| hanging(edge, [true; 2]).points(100.0, 40.0, 0.0)[0].Y;
        assert_eq!((tip(Edge::Top), tip(Edge::Bottom)), (0.0, 40.0));
    }

    #[test]
    fn a_line_around_it_keeps_its_distance() {
        for shape in [
            Shape::rounded(12.0),
            hanging(Edge::Top, [true; 2]),
            hanging(Edge::Bottom, [true; 2]),
        ] {
            let (at, around) = (
                shape.points(200.0, 40.0, 0.0),
                shape.points(200.0, 40.0, 5.0),
            );
            for b in &around {
                let away = at.iter().map(|a| (a.X - b.X).hypot(a.Y - b.Y));
                let away = away.fold(f32::MAX, f32::min);
                assert!((away - 5.0).abs() < 0.01, "{shape:?}: {away}");
            }
        }
    }

    #[test]
    fn a_ring_goes_all_around_from_the_middle_of_the_screen_side() {
        for (below, side) in [(false, 1.0), (true, 39.0)] {
            let (ring, middle) = Shape::rounded(20.0).ring(100.0, 40.0, 1.0, below);
            for end in [ring[0], ring[ring.len() - 1]] {
                assert_eq!((end.X, end.Y), (50.0, side));
            }
            assert_eq!(middle, 0.5);
        }
    }

    #[test]
    fn a_ring_leaves_out_the_screen_edge() {
        for (edge, side) in [(Edge::Top, 1.0), (Edge::Bottom, 39.0)] {
            let below = edge == Edge::Bottom;
            let (ring, middle) = hanging(edge, [true; 2]).ring(100.0, 40.0, 1.0, below);
            let (first, last) = (ring[0], ring[ring.len() - 1]);
            assert_eq!((first.Y, last.Y), (side, side));
            assert!(first.X < 0.0 && last.X > 100.0);
            assert!((middle - 0.5).abs() < 0.001, "{middle}");
            // With an end at the side of the screen it starts on the far side, and the middle is still in the middle.
            let (cut, middle) = hanging(edge, [false, true]).ring(100.0, 40.0, 1.0, below);
            assert_eq!((cut[0].Y, cut[0].X), (40.0 - side, 1.0));
            assert!(middle < 0.4, "{middle}");
        }
    }

    #[test]
    fn the_halves_make_up_the_whole() {
        let shape = hanging(Edge::Bottom, [true, false]);
        let whole = shape.points(100.0, 40.0, 0.0);
        let [left, right] = shape.halves(40.0);
        assert!(
            left[..left.len() - 2]
                .iter()
                .all(|point| whole.contains(point))
        );
        for point in &right[..right.len() - 2] {
            assert!(
                whole
                    .iter()
                    .any(|p| p.X == point.X + 100.0 && p.Y == point.Y)
            );
        }
    }
}
