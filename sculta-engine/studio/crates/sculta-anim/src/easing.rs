//! Deterministic easing functions using only multiplication and addition.

/// Named easing curves applied to a normalized parameter in `[0, 1]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Easing {
    /// Linear interpolation, `f(t) = t`.
    Linear,
    /// Quadratic ease-in, `f(t) = t^2`.
    QuadIn,
    /// Quadratic ease-out, `f(t) = 1 - (1 - t)^2`.
    QuadOut,
    /// Quadratic ease-in-out.
    QuadInOut,
    /// Cubic ease-in, `f(t) = t^3`.
    CubicIn,
    /// Cubic ease-out, `f(t) = 1 - (1 - t)^3`.
    CubicOut,
    /// Cubic ease-in-out.
    CubicInOut,
    /// Quartic ease-in, `f(t) = t^4`.
    QuartIn,
    /// Quartic ease-out, `f(t) = 1 - (1 - t)^4`.
    QuartOut,
    /// Quartic ease-in-out.
    QuartInOut,
    /// Overshooting ease-out with a slight anticipation at the end.
    BackOut,
    /// Bouncing ease-out with a standard four-piece polynomial.
    BounceOut,
}

impl Easing {
    /// Evaluates the easing at `t`, clamping `t` to `[0, 1]` first.
    ///
    /// Non-finite or NaN values are handled without panicking: NaN yields
    /// `0.0`, while infinities clamp to the endpoints.
    pub fn apply(self, t: f32) -> f32 {
        if t.is_nan() {
            return 0.0;
        }
        let t = t.clamp(0.0, 1.0);
        if t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        match self {
            Easing::Linear => t,
            Easing::QuadIn => t * t,
            Easing::QuadOut => {
                let inv = 1.0 - t;
                1.0 - inv * inv
            }
            Easing::QuadInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    let inv = 1.0 - t;
                    1.0 - 2.0 * inv * inv
                }
            }
            Easing::CubicIn => t * t * t,
            Easing::CubicOut => {
                let inv = 1.0 - t;
                1.0 - inv * inv * inv
            }
            Easing::CubicInOut => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    let inv = 1.0 - t;
                    1.0 - 4.0 * inv * inv * inv
                }
            }
            Easing::QuartIn => t * t * t * t,
            Easing::QuartOut => {
                let inv = 1.0 - t;
                let inv2 = inv * inv;
                1.0 - inv2 * inv2
            }
            Easing::QuartInOut => {
                if t < 0.5 {
                    let t2 = t * t;
                    8.0 * t2 * t2
                } else {
                    let inv = 1.0 - t;
                    let inv2 = inv * inv;
                    1.0 - 8.0 * inv2 * inv2
                }
            }
            Easing::BackOut => {
                const C1: f32 = 1.70158;
                const C3: f32 = C1 + 1.0;
                let shifted = t - 1.0;
                let shifted2 = shifted * shifted;
                1.0 + C3 * shifted2 * shifted + C1 * shifted2
            }
            Easing::BounceOut => {
                const N1: f32 = 7.5625;
                const D1: f32 = 2.75;
                if t < 1.0 / D1 {
                    N1 * t * t
                } else if t < 2.0 / D1 {
                    let shifted = t - 1.5 / D1;
                    N1 * shifted * shifted + 0.75
                } else if t < 2.5 / D1 {
                    let shifted = t - 2.25 / D1;
                    N1 * shifted * shifted + 0.9375
                } else {
                    let shifted = t - 2.625 / D1;
                    N1 * shifted * shifted + 0.984375
                }
            }
        }
    }

    /// Returns the snake-case name of this easing variant.
    pub fn name(self) -> &'static str {
        match self {
            Easing::Linear => "linear",
            Easing::QuadIn => "quad_in",
            Easing::QuadOut => "quad_out",
            Easing::QuadInOut => "quad_in_out",
            Easing::CubicIn => "cubic_in",
            Easing::CubicOut => "cubic_out",
            Easing::CubicInOut => "cubic_in_out",
            Easing::QuartIn => "quart_in",
            Easing::QuartOut => "quart_out",
            Easing::QuartInOut => "quart_in_out",
            Easing::BackOut => "back_out",
            Easing::BounceOut => "bounce_out",
        }
    }

    /// Parses the snake-case name of an easing variant.
    ///
    /// Returns `None` when `s` is not a known easing name.
    pub fn from_name(s: &str) -> Option<Easing> {
        match s {
            "linear" => Some(Easing::Linear),
            "quad_in" => Some(Easing::QuadIn),
            "quad_out" => Some(Easing::QuadOut),
            "quad_in_out" => Some(Easing::QuadInOut),
            "cubic_in" => Some(Easing::CubicIn),
            "cubic_out" => Some(Easing::CubicOut),
            "cubic_in_out" => Some(Easing::CubicInOut),
            "quart_in" => Some(Easing::QuartIn),
            "quart_out" => Some(Easing::QuartOut),
            "quart_in_out" => Some(Easing::QuartInOut),
            "back_out" => Some(Easing::BackOut),
            "bounce_out" => Some(Easing::BounceOut),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Easing;

    const ALL: [Easing; 12] = [
        Easing::Linear,
        Easing::QuadIn,
        Easing::QuadOut,
        Easing::QuadInOut,
        Easing::CubicIn,
        Easing::CubicOut,
        Easing::CubicInOut,
        Easing::QuartIn,
        Easing::QuartOut,
        Easing::QuartInOut,
        Easing::BackOut,
        Easing::BounceOut,
    ];

    #[test]
    fn endpoints_are_exact() {
        for easing in ALL {
            assert_eq!(easing.apply(0.0), 0.0, "{:?} at 0", easing);
            assert_eq!(easing.apply(1.0), 1.0, "{:?} at 1", easing);
            assert!(easing.apply(0.5).is_finite(), "{:?} at 0.5", easing);
            assert_eq!(easing.apply(-1.0), 0.0, "{:?} below 0", easing);
            assert_eq!(easing.apply(2.0), 1.0, "{:?} above 1", easing);
        }
    }

    #[test]
    fn monotonic_and_bounded() {
        for easing in ALL {
            let mut prev = easing.apply(0.0);
            for step in 1..=1000 {
                let t = step as f32 / 1000.0;
                let value = easing.apply(t);
                assert!(value.is_finite(), "{:?} at {}", easing, t);
                assert!(
                    (-0.2..=1.2).contains(&value),
                    "{:?} out of bounds at {}: {}",
                    easing,
                    t,
                    value
                );
                if !matches!(easing, Easing::BackOut | Easing::BounceOut) {
                    assert!(
                        value >= prev,
                        "{:?} decreased at {}: {} < {}",
                        easing,
                        t,
                        value,
                        prev
                    );
                }
                prev = value;
            }
        }
    }

    #[test]
    fn nan_returns_zero() {
        for easing in ALL {
            assert_eq!(easing.apply(f32::NAN), 0.0, "{:?}", easing);
        }
    }

    #[test]
    fn names_round_trip() {
        for easing in ALL {
            let name = easing.name();
            assert_eq!(Easing::from_name(name), Some(easing));
        }
        assert_eq!(Easing::from_name("nope"), None);
    }
}
