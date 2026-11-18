//! Moved references (M4b-3, spec §6.10, D79–D81): a pinned reference whose
//! version now resolves to another id. Pure: no I/O.

/// What a run does with a moved reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveAction {
    Block,
    Warn,
    Quiet,
}

impl MoveAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Block => "block",
            Self::Warn => "warn",
            Self::Quiet => "quiet",
        }
    }
}

/// Where the reference's id comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveFamily {
    Git,
    Image,
}

/// `Exact` = a full version (≥ 3 numeric release parts after an optional
/// `v`, any prerelease/suffix); `Floating` = everything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveClass {
    Exact,
    Floating,
}

impl MoveClass {
    /// `None` = no tag (an image without one): floating.
    pub fn of(version: Option<&str>) -> Self {
        match version.and_then(crate::ver::docker::parse) {
            Some(v) if v.release.len() >= 3 => Self::Exact,
            _ => Self::Floating,
        }
    }
}

/// Owner round 3 (D79). One constant per default; the toolkit fold,
/// `config show` and the README take them from here.
pub const DEFAULT_GIT_EXACT: MoveAction = MoveAction::Block;
pub const DEFAULT_IMAGE_EXACT: MoveAction = MoveAction::Warn;
pub const DEFAULT_FLOATING: MoveAction = MoveAction::Quiet;

/// `sha256:` + 12 hex of a digest, 12 chars of a commit SHA; shorter ids whole.
pub fn short_id(id: &str) -> &str {
    let keep = if id.starts_with("sha256:") {
        7 + 12
    } else {
        12
    };
    id.get(..keep).unwrap_or(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_of_table() {
        let exact = [
            "1.2.3",
            "v1.2.3",
            "1.2.3-alpine",
            "1.2.3rc1",
            "1.2.3.4",
            "v10.0.0-x",
            "20.04.1",
        ];
        for v in exact {
            assert_eq!(MoveClass::of(Some(v)), MoveClass::Exact, "{v:?}");
        }
        let floating = [
            "1",
            "1.2",
            "3.20",
            "v1",
            "24.04",
            "latest",
            "stable",
            "main",
            "feature/x",
            "",
            "abc1234",
            "20240101",
        ];
        for v in floating {
            assert_eq!(MoveClass::of(Some(v)), MoveClass::Floating, "{v:?}");
        }
        assert_eq!(MoveClass::of(None), MoveClass::Floating, "None");
    }

    #[test]
    fn short_id_table() {
        let z = format!("sha256:{}", "0".repeat(64));
        let rows = [
            (z.as_str(), "sha256:000000000000"),
            ("e3262fdd0914fa823210cdb79a8c421e2cef79d8", "e3262fdd0914"),
            ("abc", "abc"),
            ("sha256:ab", "sha256:ab"),
        ];
        for (id, want) in rows {
            assert_eq!(short_id(id), want, "{id:?}");
        }
    }

    #[test]
    fn defaults_are_owner_round_3() {
        assert_eq!(DEFAULT_GIT_EXACT, MoveAction::Block);
        assert_eq!(DEFAULT_IMAGE_EXACT, MoveAction::Warn);
        assert_eq!(DEFAULT_FLOATING, MoveAction::Quiet);
    }
}
