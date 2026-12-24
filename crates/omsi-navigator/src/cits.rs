//! The traffic light ahead (within 200 m) for the navigator: its lamps and the seconds to its
//! next change. (K-OMSI Lite: K-OMSI's C-ITS warnings of the car ahead, curves and enforcement
//! cameras, and the advised speed, are left out.) Worked out a few times a second.

use super::*;
use omsi_scene::{LensColor, LensShape, SignalHead};
use omsi_sim::traffic::{Aspect, TrafficLightController};

/// How often the light is looked for (s).
const EVERY: f32 = 0.25;
/// How far ahead (m).
const LIGHT_REACH: f64 = 200.0;

/// The lanes ahead of the bus with where each starts (m from the bus, the first negative):
/// the route's while the bus is on it, else following `guide` (the route's points, when
/// the lanes are another network's: the traffic's) and else straight on. At a junction every
/// path - left, straight, right - starts the way the road ends, so the way is told by where
/// a path goes: the one that keeps nearest the guide, or that turns least end to end.
pub(crate) fn path_along(net: &Network, route: Option<(&[usize], f32)>, bus: DVec3, heading: f64, reach: f64, guide: &[DVec3]) -> Vec<(usize, f64)> {
    let mut out = Vec::new();
    if let Some((lanes, s)) = route.filter(|r| !r.0.is_empty()) {
        let mut acc = -(s as f64);
        for &l in lanes {
            let Some(lane) = net.lanes.get(l) else { break };
            out.push((l, acc));
            acc += lane.length() as f64;
            if acc > reach {
                break;
            }
        }
        return out;
    }
    let Some((mut l, s, _)) = net.lane_along(bus, heading, LaneKind::Street, 6.0, 45.0) else { return out };
    let mut acc = -(s as f64);
    while acc <= reach && out.len() < 64 {
        out.push((l, acc));
        let lane = &net.lanes[l];
        acc += lane.length() as f64;
        let end = lane.end_heading();
        let near_guide = |n: usize| -> Option<f64> {
            let nl = &net.lanes[n];
            let (p, _) = nl.at((nl.length() * 0.6).min(25.0));
            guide.iter().map(|g| (*g - p).truncate().length()).fold(None, |m: Option<f64>, d| Some(m.map_or(d, |m| m.min(d)))).filter(|d| *d < 8.0)
        };
        let next = lane
            .next
            .iter()
            .filter(|&&n| net.lanes[n].kind == LaneKind::Street && !out.iter().any(|o| o.0 == n))
            .filter(|&&n| omsi_sim::traffic::wrap_deg(net.lanes[n].start_heading() - end).abs() < 60.0)
            .map(|&n| {
                let turn = omsi_sim::traffic::wrap_deg(net.lanes[n].end_heading() - end).abs() as f64;
                (n, near_guide(n).map_or(1000.0 + turn, |d| d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        match next {
            Some((n, _)) => l = n,
            None => break,
        }
    }
    out
}

/// The lanes with a traffic light on `way` past the lane the bus is on, with where each
/// starts (m from the bus): a lane of the way that has one, or one that starts beside it the
/// same way and has one. Korean crossing sets put the light of a stop line on a path of its
/// own, a metre long, beside the junction's path that goes on the same way; both turn as
/// little, and the way took the junction's path about as often as the light's - the signal
/// box then showed the next junction's light, or none.
pub(crate) fn lights_on_way(net: &Network, way: &[(usize, f64)]) -> Vec<(usize, f64)> {
    let mut out = Vec::new();
    for k in 1..way.len() {
        let (l, start) = way[k];
        let lane = &net.lanes[l];
        if lane.traffic_light.is_some() {
            out.push((l, start));
            continue;
        }
        let beside = net.lanes[way[k - 1].0]
            .next
            .iter()
            .copied()
            .filter(|&n| n != l)
            .filter_map(|n| {
                let s = &net.lanes[n];
                let turn = omsi_sim::traffic::wrap_deg(s.start_heading() - lane.start_heading()).abs();
                let same_way = s.length() <= 3.0 || omsi_sim::traffic::wrap_deg(s.end_heading() - lane.end_heading()).abs() < 20.0;
                (s.kind == LaneKind::Street && s.traffic_light.is_some() && turn < 15.0 && same_way).then_some((n, turn))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((n, _)) = beside {
            out.push((n, start));
        }
    }
    out
}

/// The light's state between frames.
#[derive(Default)]
pub(crate) struct Cits {
    /// The map's traffic light heads by their crossing object.
    pub heads: std::sync::Arc<HashMap<i64, Vec<SignalHead>>>,
    t: f32,
    /// The traffic light ahead, for the signal box.
    pub light: Option<LightView>,
}

/// The traffic light ahead as the signal box shows it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LightView {
    pub aspect: Aspect,
    /// Seconds to its next change (None: it does not change, as far as is known).
    pub secs: Option<u32>,
    /// The head's lenses as they are lit, left to right (a four-light head: red, yellow, the
    /// left arrow, green); empty when the map's head is not known (drawn as three discs).
    pub lenses: Vec<(LensColor, LensShape, bool)>,
}

impl Cits {
    pub fn set_heads(&mut self, heads: Vec<SignalHead>) {
        let mut by: HashMap<i64, Vec<SignalHead>> = HashMap::new();
        // (under each crossing a lens of it names)
        for h in heads {
            let mut crossings: Vec<i64> = h.lenses.iter().map(|l| l.crossing).collect();
            crossings.sort_unstable();
            crossings.dedup();
            for c in crossings {
                by.entry(c).or_default().push(h.clone());
            }
        }
        self.heads = std::sync::Arc::new(by);
    }
}

impl Navigator {
    /// Points along the route ahead (every lane's points, out to `reach` m), while the bus is on it.
    fn route_points(&self, reach: f64) -> Vec<DVec3> {
        let Some(net) = self.global.as_deref() else { return Vec::new() };
        if !self.route.on_route || self.destination.is_some() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut acc = -(self.route.s as f64);
        for &l in self.route.lanes.iter().skip(self.route.progress) {
            let Some(lane) = net.lanes.get(l) else { break };
            out.extend(lane.points.iter().copied());
            acc += lane.length() as f64;
            if acc > reach {
                break;
            }
        }
        out
    }

    pub(crate) fn update_cits(&mut self, f: &NavFrame) {
        self.cits.t -= f.dt;
        if self.cits.t > 0.0 {
            return;
        }
        self.cits.t = EVERY;
        self.cits.light = f.traffic.and_then(|t| self.light_ahead(t, f));
    }

    /// The light of the bus's own way: the junction's other paths have lights of their own -
    /// the right turn's green while the bus's way is red.
    fn light_ahead(&self, t: &TrafficSim, f: &NavFrame) -> Option<LightView> {
        let guide = self.route_points(LIGHT_REACH + 50.0);
        let way = path_along(&t.net, None, f.bus, f.heading, LIGHT_REACH, &guide);
        let lit = lights_on_way(&t.net, &way);
        let lane = lit.iter().find(|(_, d)| *d <= LIGHT_REACH).map(|l| l.0)?;
        let line = &t.net.lanes[lane];
        let (c, li) = line.traffic_light?;
        let aspect = TrafficLightController::aspect(t.light_state(c, li)?.0);
        if aspect == Aspect::Dark {
            return None;
        }
        let change_in = t.lights.get(c).and_then(|ctl| ctl.time_to_change(li));
        let stop = (line.points[0], line.start_heading() as f64);
        Some(LightView {
            aspect,
            secs: change_in
                .filter(|s| s.is_finite() && *s < 600.0)
                .map(|s| s.ceil().max(0.0) as u32),
            lenses: head_lenses(&self.cits.heads, t, c, li, stop),
        })
    }
}

/// The lenses of the head that shows light `li` of controller `c`, each lit as its own light
/// is (an arrow part may name another crossing than the discs: its own controller). Of the
/// heads that show it, the one by the stop line (`stop`: where it is and which way the lane
/// goes) - a crossing's heads for its other approaches show the light too, with other arrows
/// beside it - then one whose discs are that light rather than an arrow, then the one with
/// the most lenses (a four-light head over the plain one on the near side; a pedestrian's
/// red and green have no yellow).
pub(crate) fn head_lenses(heads: &HashMap<i64, Vec<SignalHead>>, t: &TrafficSim, c: usize, li: usize, stop: (DVec3, f64)) -> Vec<(LensColor, LensShape, bool)> {
    let ours: Vec<i64> = t.controller_of_object.iter().filter(|&(_, &k)| k == c).map(|(obj, _)| *obj).collect();
    let Some(head) = pick_head(ours.iter().filter_map(|obj| heads.get(obj)).flatten(), &ours, li, stop) else {
        return Vec::new();
    };
    head.lenses
        .iter()
        .map(|l| {
            let state = t.controller_of_object.get(&l.crossing).and_then(|&k| t.light_state(k, l.light)).map_or(-1, |s| s.0);
            let (r, y, g) = if state < 0 { (false, false, false) } else { TrafficLightController::lamps(state) };
            let on = match l.color {
                LensColor::Red => r,
                LensColor::Yellow => y,
                LensColor::Green => g,
            };
            (l.color, l.shape, on)
        })
        .collect()
}

/// Which of `heads` (of the crossing objects `ours`) `head_lenses` draws for light `li` seen
/// from the stop line `stop` (see there).
pub(crate) fn pick_head<'a>(heads: impl Iterator<Item = &'a SignalHead>, ours: &[i64], li: usize, stop: (DVec3, f64)) -> Option<&'a SignalHead> {
    let (at, h) = (stop.0, stop.1.to_radians());
    let (ahead, right) = (DVec2::new(h.sin(), h.cos()), DVec2::new(h.cos(), -h.sin()));
    // (how far from where the bus sees it: over the junction or by the line, in front of it)
    let near = |head: &SignalHead| -> Option<f64> {
        let d = (head.place? - at).truncate();
        let (fwd, side) = (d.dot(ahead), d.dot(right));
        ((-10.0..=70.0).contains(&fwd) && side.abs() <= 25.0).then(|| (d - ahead * 15.0).length())
    };
    let shows = |l: &omsi_scene::Lens| l.light == li && ours.contains(&l.crossing);
    let rank = |head: &SignalHead| {
        let near = near(head);
        (near.is_some(), head.lenses.iter().any(|l| shows(l) && l.shape == LensShape::Disc), -near.unwrap_or(0.0), head.lenses.iter().any(|l| l.color == LensColor::Yellow), head.lenses.len())
    };
    heads.filter(|h| h.lenses.iter().any(shows)).max_by(|a, b| rank(a).partial_cmp(&rank(b)).unwrap_or(std::cmp::Ordering::Equal))
}
