//! K-OMSI Lite: what gives way when the graphics card's or the computer's memory stays short.
//! The textures give way first, on every card (`World::update_texture_budget`: the far
//! scenery, then the other vehicles, then the near scenery, never the player's bus). When
//! that was not enough for [`SHORT_S`] seconds, the map is kept and drawn less far around the
//! camera, step by step down to [`LEAST_M`], and a card on the screen says so. For this
//! session only: the settings stay.

use crate::ui::{Notice, NoticeKind, push_notice};
use std::time::{Duration, Instant};

const LOOK: Duration = Duration::from_secs(1);
/// How long the memory is short before a step, and how long a step has to show.
const SHORT_S: u32 = 10;
const SETTLE_S: u32 = 20;
const LEAST_M: f64 = 300.0;
/// Memory free in the computer under which Windows is swapping (bytes).
const RAM_SHORT: u64 = 500 << 20;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Short {
    Card,
    Computer,
}

#[derive(Debug, PartialEq)]
enum Step {
    /// The map this far around the camera from now on (m).
    Nearer(f64),
    /// Nothing left to give.
    Least,
}

#[derive(Default)]
pub(crate) struct Relief {
    looked: Option<Instant>,
    short_s: u32,
    settle_s: u32,
    limit: Option<f64>,
    least_said: bool,
}

impl Relief {
    /// One look, a second after the last; `now_m` is how far the map is kept now.
    fn second(&mut self, short: bool, now_m: f64) -> Option<Step> {
        if self.settle_s > 0 {
            self.settle_s -= 1;
            return None;
        }
        self.short_s = if short { self.short_s + 1 } else { 0 };
        if self.short_s < SHORT_S {
            return None;
        }
        self.short_s = 0;
        self.settle_s = SETTLE_S;
        if now_m > LEAST_M {
            let m = (now_m * 0.7 / 50.0).round() * 50.0;
            let m = m.max(LEAST_M);
            self.limit = Some(m);
            return Some(Step::Nearer(m));
        }
        (!std::mem::replace(&mut self.least_said, true)).then_some(Step::Least)
    }
}

/// Once a second of play: whether the memory is short, and the next step when it stays so.
pub(crate) fn look(app: &mut crate::App) {
    let relief = &mut app.perf.memory_relief;
    if app.player.is_none() || relief.looked.is_some_and(|t| t.elapsed() < LOOK) {
        return;
    }
    relief.looked = Some(Instant::now());
    let (Some(r), Some(w), Some(scene), Some(streamer)) = (
        app.renderer.as_mut(),
        app.world.as_ref(),
        app.scene.as_ref(),
        app.gfx.streamer.as_mut(),
    ) else {
        return;
    };
    let card = r.gpu_memory(scene);
    let cap = card.cap(crate::memory::video_memory_limit(&app.settings));
    let held = card.total().saturating_sub(r.gpu_holes());
    let card_short =
        card.budget.is_some_and(|b| card.total() > b) || (cap > 0 && held > cap + cap / 50);
    let short = if card_short || w.textures_over_budget() {
        Some(Short::Card)
    } else {
        omsi_platform::memory::free_memory()
            .is_some_and(|free| free < RAM_SHORT)
            .then_some(Short::Computer)
    };
    let step = relief.second(short.is_some(), streamer.load_radius);
    // (kept at every look: a changed graphics setting brings the renderer's back)
    if let Some(m) = relief.limit {
        let m = m.max(omsi_map::tile_size().min(LEAST_M));
        if streamer.load_radius > m {
            streamer.unload_radius -= streamer.load_radius - m;
            streamer.load_radius = m;
        }
        let drawn = &mut r.options.max_obj_dist;
        if *drawn <= 0.0 || *drawn > m as f32 {
            *drawn = m as f32;
        }
    }
    let (Some(step), Some(short)) = (step, short) else {
        return;
    };
    log::warn!(
        "memory short ({short:?}: the card holds {:.0} MB of {:.0} MB, free in the computer {:.0} MB): {step:?}",
        card.total() as f64 / 1e6,
        card.budget.unwrap_or(cap) as f64 / 1e6,
        omsi_platform::memory::free_memory().unwrap_or(0) as f64 / 1e6
    );
    let text = match (&step, short) {
        (Step::Nearer(m), Short::Card) => omsi_ui::i18n::tr_fill(
            "The graphics card's memory is short: the map is now shown {m} m around you",
            &[("{m}", &(*m as i64))],
        ),
        (Step::Nearer(m), Short::Computer) => omsi_ui::i18n::tr_fill(
            "The computer's memory is short: the map is now shown {m} m around you",
            &[("{m}", &(*m as i64))],
        ),
        (Step::Least, _) => omsi_ui::tr(
            "Memory is still short: close other programs or choose a lighter preset in Options › Graphics",
        )
        .into_owned(),
    };
    push_notice(
        &mut app.menus.notices,
        Notice {
            kind: NoticeKind::Warn,
            text,
            left: 12.0,
            total: 12.0,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(r: &mut Relief, n: u32, short: bool, m: f64) -> Vec<Step> {
        (0..n).filter_map(|_| r.second(short, m)).collect()
    }

    #[test]
    fn the_map_comes_nearer_only_while_the_memory_stays_short() {
        let mut r = Relief::default();
        assert!(seconds(&mut r, 9, true, 600.0).is_empty());
        assert!(seconds(&mut r, 1, false, 600.0).is_empty());
        assert!(seconds(&mut r, 9, true, 600.0).is_empty());
        assert_eq!(seconds(&mut r, 1, true, 600.0), [Step::Nearer(400.0)]);
        // (a step has its time to show before the next)
        assert!(seconds(&mut r, SETTLE_S + 9, true, 400.0).is_empty());
        assert_eq!(seconds(&mut r, 1, true, 400.0), [Step::Nearer(300.0)]);
    }

    #[test]
    fn at_the_least_it_is_said_once() {
        let mut r = Relief::default();
        assert_eq!(seconds(&mut r, 200, true, 300.0), [Step::Least]);
        assert_eq!(r.limit, None);
    }
}
