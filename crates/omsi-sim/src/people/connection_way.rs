//! The straight way of a passenger changing to another stop: not through a bus that stands
//! there (#5895), nor over a carriageway.

use super::*;

/// The centre lines of the streets around the buses people get off now.
#[derive(Default)]
pub struct StreetsNear {
    /// What they were looked up for: the buses, where they stand (10 m), and how many lanes
    /// the network had.
    of: (Vec<(BusId, (i64, i64))>, usize),
    pub lines: Vec<(DVec2, DVec2)>,
}

/// How far a stop to change to may be (m), as `try_connection` has it.
const REACH: f64 = 80.0;

impl StreetsNear {
    /// Look the streets up again when another bus lets people off, or one stands elsewhere.
    pub fn update(&mut self, net: &Network, buses: &[BusNow]) {
        let mut of: Vec<_> = buses
            .iter()
            .filter(|b| b.speed.abs() < 1.0 && b.exit_open.iter().any(|o| *o))
            .map(|b| (b.id, ((b.pos.x / 10.0) as i64, (b.pos.y / 10.0) as i64)))
            .collect();
        of.sort_unstable_by_key(|o| (o.1, format!("{:?}", o.0)));
        if self.of.0 == of && self.of.1 == net.lanes.len() {
            return;
        }
        let mut lanes: HashSet<usize> = HashSet::new();
        for b in buses.iter().filter(|b| of.iter().any(|o| o.0 == b.id)) {
            let reach = DVec3::new(REACH + 15.0, REACH + 15.0, 0.0);
            let (lo, hi) = (
                Network::grid_cell(b.pos - reach),
                Network::grid_cell(b.pos + reach),
            );
            for x in lo.0..=hi.0 {
                for y in lo.1..=hi.1 {
                    lanes.extend(net.grid.get(&(x, y)).into_iter().flatten().copied());
                }
            }
        }
        self.lines.clear();
        for l in lanes.into_iter().filter_map(|i| net.lanes.get(i)) {
            if l.kind == LaneKind::Street {
                let pairs = l.points.windows(2);
                self.lines
                    .extend(pairs.map(|w| (w[0].truncate(), w[1].truncate())));
            }
        }
        self.of = (of, net.lanes.len());
    }

    /// Whether the straight way goes over the middle of a street's lane.
    pub fn crossed(&self, from: DVec3, to: DVec3) -> bool {
        let (from, to) = (from.truncate(), to.truncate());
        self.lines
            .iter()
            .any(|(a, b)| segments_cross(from, to, *a, *b))
    }
}

/// Whether the straight way goes through the saloon of a standing bus. A door's point lies
/// just inside the bus's side, so only its core counts.
pub fn through_a_bus(from: DVec3, to: DVec3, buses: &[BusNow]) -> bool {
    let (from, to) = (from.truncate(), to.truncate());
    (buses.iter().filter(|b| b.speed.abs() < 1.0))
        .flat_map(|b| b.blocks())
        .any(|b| {
            let (s, c) = b.heading.sin_cos();
            let right = DVec2::new(c, -s) * b.half.x * 0.5;
            let fwd = DVec2::new(s, c) * (b.half.y - 0.5);
            [right + fwd, right - fwd]
                .iter()
                .any(|d| segments_cross(from, to, b.center - *d, b.center + *d))
        })
}
