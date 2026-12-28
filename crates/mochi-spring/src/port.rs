//! Pure damped spring physics and frame opacity cross-fade math.

#![forbid(unsafe_code)]

/// Critically or under-damped spring state stepped at fixed sub-intervals.
///
/// # Examples
///
/// ```
/// use mochi_spring::port::Spring;
///
/// let mut s = Spring::new(0.0, 0.1);
/// s.target = 100.0;
/// for _ in 0..200 {
///     if !s.step(0.01) {
///         break;
///     }
/// }
/// assert!((s.value - 100.0).abs() < 0.1);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f64,
    pub velocity: f64,
    pub target: f64,
    pub stiffness: f64,
    pub damping_ratio: f64,
    pub epsilon: f64,
}

impl Spring {
    pub fn new(value: f64, epsilon: f64) -> Self {
        Self {
            value,
            velocity: 0.0,
            target: value,
            stiffness: 400.0,
            damping_ratio: 1.0,
            epsilon,
        }
    }

    pub fn snap(&mut self) {
        self.value = self.target;
        self.velocity = 0.0;
    }

    pub fn step(&mut self, mut seconds: f64) -> bool {
        if self.value == self.target
            && self.velocity == 0.0
            && self.value.is_finite()
            && self.stiffness.is_finite()
            && self.stiffness > 0.0
            && self.damping_ratio.is_finite()
            && self.damping_ratio >= 0.0
            && self.epsilon.is_finite()
            && self.epsilon > 0.0
        {
            return false;
        }
        if !self.value.is_finite() {
            self.value = 0.0;
        }
        if !self.velocity.is_finite() {
            self.velocity = 0.0;
        }
        if !self.target.is_finite() {
            self.target = 0.0;
        }
        if !self.stiffness.is_finite() || self.stiffness <= 0.0 {
            self.stiffness = 400.0;
        }
        if !self.damping_ratio.is_finite() || self.damping_ratio < 0.0 {
            self.damping_ratio = 1.0;
        }
        if !self.epsilon.is_finite() || self.epsilon <= 0.0 {
            self.epsilon = 0.002;
        }
        if !seconds.is_finite() || seconds < 0.0 {
            seconds = 0.0;
        }
        seconds = seconds.min(1.0);

        let damping = 2.0 * self.stiffness.sqrt() * self.damping_ratio;
        while seconds > 0.0 {
            let dt = seconds.min(1.0 / 240.0);
            let acceleration =
                self.stiffness * (self.target - self.value) - damping * self.velocity;
            self.velocity += acceleration * dt;
            self.value += self.velocity * dt;
            seconds -= dt;
        }

        if (self.target - self.value).abs() < self.epsilon
            && self.velocity.abs() < self.epsilon * 10.0
        {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        true
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionParams {
    pub stiffness: f64,
    pub damping_ratio: f64,
}

pub fn shape_motion(expanded: bool, calm_motion: bool) -> MotionParams {
    let (stiffness, damping_ratio) = match (expanded, calm_motion) {
        (true, false) => (400.0, 1.0),
        (true, true) => (420.0, 1.0),
        (false, false) => (520.0, 1.0),
        (false, true) => (600.0, 1.0),
    };
    MotionParams {
        stiffness,
        damping_ratio,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameOpacities {
    pub compact_opacity: f64,
    pub expanded_opacity: f64,
    pub compact_view_opacity: f64,
    pub ambient_view_opacity: f64,
    pub privacy_dots_opacity: f64,
    pub hud_view_opacity: f64,
    pub news_view_opacity: f64,
    pub expanded_hit_test: bool,
}

/// The `expand_progress` band over which the compact and expanded views cross-fade.
///
/// The two views are complementary: outside this band exactly one is fully
/// opaque, inside it they trade opacity so their sum is always 1. The original
/// thresholds were not complementary (compact finished at 0.28 while expanded
/// only began at 0.32, and 0.35/0.45 when closing), which left a band where both
/// had faded to zero and the notch rendered as a content-less black pill.
const FADE_START: f64 = 0.08;
const FADE_END: f64 = 0.42;

pub fn compute_frame_opacities(
    mut expand_progress: f64,
    mut hud_value: f64,
    mut ambient_value: f64,
    overlay_is_news: bool,
) -> FrameOpacities {
    if expand_progress.is_nan() {
        expand_progress = 0.0;
    }
    if hud_value.is_nan() {
        hud_value = 0.0;
    }
    if ambient_value.is_nan() {
        ambient_value = 0.0;
    }

    let fade_span = FADE_END - FADE_START;
    let (compact_opacity, expanded_opacity) = if expand_progress <= FADE_START {
        (1.0, 0.0)
    } else if expand_progress >= FADE_END {
        (0.0, 1.0)
    } else {
        let shown = (FADE_END - expand_progress) / fade_span;
        (shown, 1.0 - shown)
    };

    let overlay = hud_value.clamp(0.0, 1.0);
    let ambient = ambient_value.clamp(0.0, 1.0);
    let under_overlay = compact_opacity * (1.0 - overlay);

    FrameOpacities {
        compact_opacity,
        expanded_opacity,
        compact_view_opacity: under_overlay * (1.0 - ambient),
        ambient_view_opacity: under_overlay * ambient,
        privacy_dots_opacity: compact_opacity * if overlay_is_news { 1.0 - overlay } else { 1.0 },
        hud_view_opacity: if overlay_is_news {
            0.0
        } else {
            compact_opacity * overlay
        },
        news_view_opacity: if overlay_is_news {
            compact_opacity * overlay
        } else {
            0.0
        },
        expanded_hit_test: expand_progress > 0.7,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_settles_at_100hz() {
        let mut s = Spring::new(120.0, 0.1);
        s.target = 520.0;
        s.stiffness = 400.0;
        s.damping_ratio = 1.0;
        for _ in 0..300 {
            if !s.step(0.01) {
                break;
            }
        }
        assert!((s.value - 520.0).abs() < 0.1);
    }

    #[test]
    fn opacities_crossfade_thresholds() {
        let open_mid = compute_frame_opacities(0.5, 0.0, 0.0, false);
        assert_eq!(open_mid.compact_opacity, 0.0);
        assert!(open_mid.expanded_opacity > 0.3);
    }

    #[test]
    fn crossfade_never_sets_both_views_fully_transparent() {
        // The collapse/expand gap users see as a brief flicker: a progress band
        // where the compact view has already faded out but the expanded view has
        // not yet faded in, leaving nothing drawn inside the notch silhouette.
        let mut prev_compact = 1.0;
        for step in 0..=100 {
            let p = step as f64 / 100.0;
            let op = compute_frame_opacities(p, 0.0, 0.0, false);
            let coverage = op.compact_opacity + op.expanded_opacity;
            assert!(
                (coverage - 1.0).abs() < 1e-9,
                "at progress {p} coverage was {coverage} — the notch would render blank"
            );
            // The handover is monotonic: no band where compact comes back.
            assert!(
                op.compact_opacity <= prev_compact + 1e-9,
                "compact opacity rose at progress {p}"
            );
            prev_compact = op.compact_opacity;
        }
    }

    #[test]
    fn crossfade_hides_compact_before_panel_interactive_band() {
        // `render_notch` treats progress > 0.7 as the interactive/visible band. The
        // compact view must be gone well before then so no stale content survives
        // into the settled expanded frame.
        for step in 0..=100 {
            let p = 0.7 + (step as f64) / 100.0 * 0.3;
            let op = compute_frame_opacities(p, 0.0, 0.0, false);
            assert_eq!(op.compact_opacity, 0.0, "compact still visible at {p}");
        }
    }
}
