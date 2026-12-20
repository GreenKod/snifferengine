use super::ScrollPhysics;
use crate::ui::event::{EventBus, UiEvent};
use std::collections::HashMap;

/// Per-widget scroll state snapshot produced during a single [`ScrollTickCoordinator::tick`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollStepEntry {
    pub widget_id: u64,
    pub pos_x: f32,
    pub pos_y: f32,
    pub vel_x: f32,
    pub moved_or_dragging: bool,
    pub snap_page: Option<usize>,
}

/// Summary returned by [`ScrollTickCoordinator::tick`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollTickOutcome {
    pub physics_active: bool,
    pub indicator_page: Option<f32>,
}

/// Reusable per-frame scroll/snap coordinator that eliminates per-frame `Vec` and
/// `HashMap` allocations across platform render loops.
#[derive(Debug, Default)]
pub struct ScrollTickCoordinator {
    phys_ids: Vec<u64>,
    scroll_offsets: HashMap<u64, (f32, f32)>,
    steps: Vec<ScrollStepEntry>,
}

impl ScrollTickCoordinator {
    /// Refreshes the reusable offset map with live scroll positions without
    /// reallocating its backing storage on steady-state frames.
    #[allow(clippy::implicit_hasher)]
    pub fn snapshot_offsets(
        &mut self,
        scroll_physics: &HashMap<u64, ScrollPhysics>,
    ) -> &HashMap<u64, (f32, f32)> {
        self.scroll_offsets.clear();
        for (&id, phys) in scroll_physics {
            self.scroll_offsets.insert(id, (phys.pos_x, phys.pos_y));
        }
        &self.scroll_offsets
    }

    /// Ticks every registered [`ScrollPhysics`] instance, resolves horizontal
    /// snap pages and indicator progress, emits [`UiEvent::PageSnapped`] when
    /// a snap settles, and records reusable per-widget results.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_possible_wrap,
        clippy::implicit_hasher
    )]
    pub fn tick(
        &mut self,
        scroll_physics: &mut HashMap<u64, ScrollPhysics>,
        event_bus: &EventBus,
        last_indicator_page: &mut Option<f32>,
        dt: f32,
    ) -> ScrollTickOutcome {
        self.scroll_offsets.clear();
        self.phys_ids.clear();
        self.steps.clear();

        self.phys_ids.extend(scroll_physics.keys().copied());
        let mut physics_active = false;

        for idx in 0..self.phys_ids.len() {
            let sv_id = self.phys_ids[idx];
            let Some(phys) = scroll_physics.get_mut(&sv_id) else {
                continue;
            };

            let moved = phys.tick(dt);
            let moved_or_dragging = moved || phys.is_dragging;
            if moved_or_dragging {
                physics_active = true;
            }

            let mut snap_page = None;
            if let Some(snap_width) = phys.snap_x
                && snap_width > 0.0
            {
                let max_page = (phys.page_count.unwrap_or(1) as i32 - 1).max(0);
                let page_float = (phys.pos_x / snap_width).clamp(0.0, max_page as f32);
                let clamped_page = page_float.round() as usize;

                snap_page = Some(clamped_page);
                phys.last_snap_page = clamped_page as i32;

                if phys.snap_just_completed && phys.on_snap.is_some() {
                    event_bus.push(UiEvent::PageSnapped {
                        widget_id: sv_id,
                        page: clamped_page as i32,
                    });
                }

                let target_page_float = if phys.snap_just_completed {
                    clamped_page as f32
                } else {
                    page_float
                };

                let page_moved = phys.is_dragging
                    || phys.vel_x.abs() > 0.001
                    || phys.spring_sim_x.is_some()
                    || phys.snap_just_completed
                    || last_indicator_page.is_none_or(|p| (p - target_page_float).abs() > 0.002);

                if page_moved {
                    *last_indicator_page = Some(target_page_float);
                    physics_active = true;
                }
            }

            self.scroll_offsets.insert(sv_id, (phys.pos_x, phys.pos_y));
            self.steps.push(ScrollStepEntry {
                widget_id: sv_id,
                pos_x: phys.pos_x,
                pos_y: phys.pos_y,
                vel_x: phys.vel_x,
                moved_or_dragging,
                snap_page,
            });
        }

        ScrollTickOutcome {
            physics_active,
            indicator_page: *last_indicator_page,
        }
    }

    /// Reusable map of `(pos_x, pos_y)` offsets from the latest tick or snapshot.
    #[must_use]
    pub fn offsets(&self) -> &HashMap<u64, (f32, f32)> {
        &self.scroll_offsets
    }

    /// Reusable per-widget step metadata from the latest [`Self::tick`] call.
    #[must_use]
    pub fn steps(&self) -> &[ScrollStepEntry] {
        &self.steps
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn free_scroll_updates_offsets_and_settles() {
        let mut coordinator = ScrollTickCoordinator::default();
        let mut physics = HashMap::new();
        let event_bus = EventBus::default();
        let mut indicator = None;

        let sv = ScrollPhysics {
            max_y: Some(500.0),
            vel_y: 400.0,
            ..ScrollPhysics::default()
        };
        physics.insert(42, sv);

        let first = coordinator.tick(&mut physics, &event_bus, &mut indicator, 1.0 / 60.0);
        assert!(first.physics_active);
        let offset = coordinator.offsets().get(&42).copied().unwrap();
        assert!(offset.1 > 0.0);
        assert_eq!(coordinator.steps().len(), 1);
        assert!(coordinator.steps()[0].moved_or_dragging);
        assert_eq!(coordinator.steps()[0].snap_page, None);

        // Let momentum settle completely.
        let mut settled = false;
        for _ in 0..600 {
            let outcome = coordinator.tick(&mut physics, &event_bus, &mut indicator, 1.0 / 60.0);
            if !outcome.physics_active {
                settled = true;
                break;
            }
        }
        assert!(settled);
        assert_eq!(indicator, None);
    }

    #[test]
    fn snap_completion_emits_event_and_updates_indicator() {
        let mut coordinator = ScrollTickCoordinator::default();
        let mut physics = HashMap::new();
        let event_bus = EventBus::default();
        let mut indicator = None;

        let sv = ScrollPhysics {
            snap_x: Some(400.0),
            snap_target_x: Some(400.0),
            page_count: Some(4),
            on_snap: Some("on_page".to_string()),
            pos_x: 390.0,
            vel_x: 0.0,
            ..ScrollPhysics::default()
        };
        physics.insert(7, sv);

        let mut saw_snap_event = false;
        for _ in 0..180 {
            let _ = coordinator.tick(&mut physics, &event_bus, &mut indicator, 1.0 / 60.0);
            for event in event_bus.drain() {
                if matches!(
                    event,
                    UiEvent::PageSnapped {
                        widget_id: 7,
                        page: 1
                    }
                ) {
                    saw_snap_event = true;
                }
            }
            if saw_snap_event {
                break;
            }
        }

        assert!(saw_snap_event);
        assert_eq!(physics.get(&7).unwrap().last_snap_page, 1);
        assert_eq!(indicator, Some(1.0));
    }

    #[test]
    fn indicator_clamps_bounds_and_stationary_pager_is_idle() {
        let mut coordinator = ScrollTickCoordinator::default();
        let mut physics = HashMap::new();
        let event_bus = EventBus::default();
        let mut indicator = None;

        let sv = ScrollPhysics {
            snap_x: Some(300.0),
            page_count: Some(3),
            pos_x: 999.0,
            ..ScrollPhysics::default()
        };
        physics.insert(1, sv);

        let first = coordinator.tick(&mut physics, &event_bus, &mut indicator, 1.0 / 60.0);
        assert!(first.physics_active);
        assert_eq!(indicator, Some(2.0));

        // Reset to an in-bounds, stationary page with matching indicator.
        let sv_mut = physics.get_mut(&1).unwrap();
        sv_mut.pos_x = 300.0;
        sv_mut.vel_x = 0.0;
        sv_mut.spring_sim_x = None;
        sv_mut.snap_just_completed = false;
        indicator = Some(1.0);

        let idle = coordinator.tick(&mut physics, &event_bus, &mut indicator, 1.0 / 60.0);
        assert!(!idle.physics_active);
        assert_eq!(indicator, Some(1.0));
    }

    #[test]
    fn snapshot_offsets_clears_stale_ids_without_reallocating() {
        let mut coordinator = ScrollTickCoordinator::default();
        let mut physics = HashMap::new();

        let a = ScrollPhysics {
            pos_x: 10.0,
            pos_y: 20.0,
            ..ScrollPhysics::default()
        };
        let b = ScrollPhysics {
            pos_x: 30.0,
            pos_y: 40.0,
            ..ScrollPhysics::default()
        };
        physics.insert(1, a);
        physics.insert(2, b);

        let _ = coordinator.snapshot_offsets(&physics);
        let initial_cap = coordinator.offsets().capacity();
        assert_eq!(coordinator.offsets().len(), 2);

        physics.remove(&1);
        physics.get_mut(&2).unwrap().pos_x = 99.0;

        let snap = coordinator.snapshot_offsets(&physics);
        assert_eq!(snap.len(), 1);
        assert!(!snap.contains_key(&1));
        assert_eq!(snap.get(&2), Some(&(99.0, 40.0)));
        assert_eq!(snap.capacity(), initial_cap);
    }
}
