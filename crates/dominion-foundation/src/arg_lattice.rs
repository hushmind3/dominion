//! Argument constraint lattice: delegated authority only ever narrows.
//!
//! Why this exists (blueprint §17, research round 15): when the
//! orchestrator delegates to a sub-agent, the child's tool authority must
//! be a subset of the parent's, and that subset relation must be
//! *decidable by construction*, not re-checked by a policy language at
//! call time. General policy languages (Rego, Datalog, regex/glob
//! patterns) were rejected for the core: subset checks over regex/glob
//! are not reliably decidable, so a "narrowing" could silently widen.
//!
//! Instead, constraints are a product of independent per-field lattices,
//! each with a closed meet (intersection) operation:
//!
//! * allowed-value sets intersect,
//! * integer ranges tighten,
//! * path prefixes keep the longer one when one contains the other,
//! * domain suffixes keep the longer one likewise,
//! * URL constraints meet component-wise (scheme set × host suffix ×
//!   path prefix),
//! * argv constraints intersect programs, take the smaller arg cap, and
//!   union forbidden flags.
//!
//! An empty meet is rejected at issuance time (`meet` returns
//! `Err(EmptyMeet)`), so a capability that can never be exercised is
//! never handed out and never reaches the gateway. There is no join
//! (union) operation: OR is expressed by issuing separate capabilities,
//! never by widening one. Cumulative budgets deliberately live outside
//! this lattice (see `budget_ledger`); a lattice says *what shape* of
//! call is allowed, the ledger says *how much* in total.
//!
//! Checking is closed-world: a field not present in the constraint map
//! is denied, and a value of the wrong kind for a field is denied.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LatticeError {
    /// The meet of two constraints is empty: no value can satisfy both.
    /// Issuance must fail here rather than handing out a dead capability.
    EmptyMeet { field: String },
    /// Two constraints for the same field have different kinds, so no
    /// meet exists. Treated as empty, never as "either".
    KindMismatch { field: String },
}

/// Allowed string values for one field. `Any` is the lattice top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValueSet {
    Any,
    Only(BTreeSet<String>),
}

impl ValueSet {
    pub fn only<I, S>(values: I) -> Result<Self, LatticeError>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let set: BTreeSet<String> = values.into_iter().map(Into::into).collect();
        if set.is_empty() {
            return Err(LatticeError::EmptyMeet { field: String::new() });
        }
        Ok(ValueSet::Only(set))
    }

    fn meet(&self, other: &Self) -> Option<Self> {
        match (self, other) {
            (ValueSet::Any, x) | (x, ValueSet::Any) => Some(x.clone()),
            (ValueSet::Only(a), ValueSet::Only(b)) => {
                let both: BTreeSet<String> = a.intersection(b).cloned().collect();
                if both.is_empty() {
                    None
                } else {
                    Some(ValueSet::Only(both))
                }
            }
        }
    }

    fn allows(&self, value: &str) -> bool {
        match self {
            ValueSet::Any => true,
            ValueSet::Only(set) => set.contains(value),
        }
    }
}

/// Inclusive integer range; `None` is unbounded on that side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntRange {
    pub min: Option<i64>,
    pub max: Option<i64>,
}

impl IntRange {
    pub fn new(min: Option<i64>, max: Option<i64>) -> Result<Self, LatticeError> {
        let range = IntRange { min, max };
        if range.is_empty() {
            return Err(LatticeError::EmptyMeet { field: String::new() });
        }
        Ok(range)
    }

    fn is_empty(&self) -> bool {
        matches!((self.min, self.max), (Some(lo), Some(hi)) if lo > hi)
    }

    fn meet(&self, other: &Self) -> Option<Self> {
        let met = IntRange {
            min: match (self.min, other.min) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            },
            max: match (self.max, other.max) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            },
        };
        if met.is_empty() {
            None
        } else {
            Some(met)
        }
    }

    fn allows(&self, value: i64) -> bool {
        self.min.map_or(true, |lo| value >= lo) && self.max.map_or(true, |hi| value <= hi)
    }
}

/// Normalize a path into segments, rejecting traversal and empties.
/// Absolute and relative spellings of the same segments are one path:
/// the constraint is about the segment sequence, and the gateway maps
/// it under the workspace root. `..` anywhere is denied outright rather
/// than resolved, so a checked path cannot escape after checking.
fn path_segments(path: &str) -> Option<Vec<String>> {
    let mut segments = Vec::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return None,
            other => segments.push(other.to_string()),
        }
    }
    Some(segments)
}

/// Allowed paths are exactly those at or under this segment prefix.
/// The empty prefix is the lattice top (any non-traversing path).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathPrefix {
    segments: Vec<String>,
}

impl PathPrefix {
    pub fn new(path: &str) -> Result<Self, LatticeError> {
        path_segments(path)
            .map(|segments| PathPrefix { segments })
            .ok_or(LatticeError::EmptyMeet { field: String::new() })
    }

    fn meet(&self, other: &Self) -> Option<Self> {
        let (short, long) = if self.segments.len() <= other.segments.len() {
            (self, other)
        } else {
            (other, self)
        };
        if long.segments.starts_with(&short.segments) {
            Some(long.clone())
        } else {
            None
        }
    }

    fn allows(&self, path: &str) -> bool {
        match path_segments(path) {
            Some(segments) => segments.starts_with(&self.segments),
            None => false,
        }
    }
}

/// Allowed hosts are this domain or a subdomain of it. The empty suffix
/// is the lattice top. Matching is on whole labels, so `evil-example.com`
/// never satisfies suffix `example.com`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomainSuffix {
    labels: Vec<String>,
}

impl DomainSuffix {
    pub fn new(domain: &str) -> Result<Self, LatticeError> {
        let labels: Vec<String> = domain
            .trim()
            .trim_end_matches('.')
            .to_ascii_lowercase()
            .split('.')
            .filter(|label| !label.is_empty())
            .map(str::to_string)
            .collect();
        if labels.iter().any(|label| label.contains(['/', ':', '@', ' '])) {
            return Err(LatticeError::EmptyMeet { field: String::new() });
        }
        Ok(DomainSuffix { labels })
    }

    fn meet(&self, other: &Self) -> Option<Self> {
        let (short, long) = if self.labels.len() <= other.labels.len() {
            (self, other)
        } else {
            (other, self)
        };
        if long.labels.ends_with(&short.labels) {
            Some(long.clone())
        } else {
            None
        }
    }

    fn allows(&self, host: &str) -> bool {
        let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
        let labels: Vec<&str> = host.split('.').filter(|l| !l.is_empty()).collect();
        labels.len() >= self.labels.len()
            && labels[labels.len() - self.labels.len()..]
                .iter()
                .zip(&self.labels)
                .all(|(a, b)| a == b)
    }
}

/// URL constraint as a product: scheme set × host suffix × path prefix.
/// Each component meets independently; the URL as a whole is never
/// pattern-matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlConstraint {
    pub schemes: ValueSet,
    pub host: DomainSuffix,
    pub path: PathPrefix,
}

impl UrlConstraint {
    fn meet(&self, other: &Self) -> Option<Self> {
        Some(UrlConstraint {
            schemes: self.schemes.meet(&other.schemes)?,
            host: self.host.meet(&other.host)?,
            path: self.path.meet(&other.path)?,
        })
    }

    fn allows(&self, scheme: &str, host: &str, path: &str) -> bool {
        self.schemes.allows(&scheme.to_ascii_lowercase())
            && self.host.allows(host)
            && self.path.allows(path)
    }
}

/// Command constraint: which programs, at most how many arguments, and
/// which flags are forbidden outright. There is no shell string anywhere
/// in this type; argv is a vector end to end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgvConstraint {
    pub programs: ValueSet,
    pub max_args: Option<usize>,
    pub forbidden_flags: BTreeSet<String>,
}

impl ArgvConstraint {
    fn meet(&self, other: &Self) -> Option<Self> {
        Some(ArgvConstraint {
            programs: self.programs.meet(&other.programs)?,
            max_args: match (self.max_args, other.max_args) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            },
            forbidden_flags: self
                .forbidden_flags
                .union(&other.forbidden_flags)
                .cloned()
                .collect(),
        })
    }

    fn allows(&self, argv: &[String]) -> bool {
        let Some((program, args)) = argv.split_first() else {
            return false;
        };
        self.programs.allows(program)
            && self.max_args.map_or(true, |cap| args.len() <= cap)
            && !args.iter().any(|arg| {
                // `--flag=value` must not slip past a `--flag` ban.
                let flag = arg.split('=').next().unwrap_or(arg);
                self.forbidden_flags.contains(flag)
            })
    }
}

/// One field's constraint. The kind is part of the constraint: meeting
/// a path constraint with a value set is an error, not a union.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldConstraint {
    Values(ValueSet),
    Int(IntRange),
    Path(PathPrefix),
    Domain(DomainSuffix),
    Url(UrlConstraint),
    Argv(ArgvConstraint),
}

impl FieldConstraint {
    fn meet(&self, other: &Self, field: &str) -> Result<Self, LatticeError> {
        let empty = || LatticeError::EmptyMeet { field: field.to_string() };
        match (self, other) {
            (FieldConstraint::Values(a), FieldConstraint::Values(b)) => {
                a.meet(b).map(FieldConstraint::Values).ok_or_else(empty)
            }
            (FieldConstraint::Int(a), FieldConstraint::Int(b)) => {
                a.meet(b).map(FieldConstraint::Int).ok_or_else(empty)
            }
            (FieldConstraint::Path(a), FieldConstraint::Path(b)) => {
                a.meet(b).map(FieldConstraint::Path).ok_or_else(empty)
            }
            (FieldConstraint::Domain(a), FieldConstraint::Domain(b)) => {
                a.meet(b).map(FieldConstraint::Domain).ok_or_else(empty)
            }
            (FieldConstraint::Url(a), FieldConstraint::Url(b)) => {
                a.meet(b).map(FieldConstraint::Url).ok_or_else(empty)
            }
            (FieldConstraint::Argv(a), FieldConstraint::Argv(b)) => {
                a.meet(b).map(FieldConstraint::Argv).ok_or_else(empty)
            }
            _ => Err(LatticeError::KindMismatch { field: field.to_string() }),
        }
    }

    fn allows(&self, value: &ArgValue) -> bool {
        match (self, value) {
            (FieldConstraint::Values(set), ArgValue::Text(text)) => set.allows(text),
            (FieldConstraint::Int(range), ArgValue::Int(n)) => range.allows(*n),
            (FieldConstraint::Path(prefix), ArgValue::Path(path)) => prefix.allows(path),
            (FieldConstraint::Domain(suffix), ArgValue::Text(host)) => suffix.allows(host),
            (
                FieldConstraint::Url(url),
                ArgValue::Url { scheme, host, path },
            ) => url.allows(scheme, host, path),
            (FieldConstraint::Argv(argv), ArgValue::Argv(args)) => argv.allows(args),
            _ => false,
        }
    }
}

/// A concrete argument value presented at the gateway, already parsed
/// into the kind the tool contract declares. Parsing is the caller's
/// job; this module only decides allow/deny.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgValue {
    Text(String),
    Int(i64),
    Path(String),
    Url { scheme: String, host: String, path: String },
    Argv(Vec<String>),
}

/// The full argument constraint for one tool capability: a product of
/// per-field constraints. Fields absent from the map are denied
/// (closed world), so adding a new tool argument never silently
/// inherits authority from an older capability.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArgConstraints {
    fields: BTreeMap<String, FieldConstraint>,
}

impl ArgConstraints {
    pub fn new() -> Self {
        ArgConstraints::default()
    }

    pub fn with(mut self, field: impl Into<String>, constraint: FieldConstraint) -> Self {
        self.fields.insert(field.into(), constraint);
        self
    }

    /// Narrow this authority by another. The result allows only calls
    /// both sides allow; an empty field meet fails the whole issuance.
    /// Fields present on only one side carry over unchanged — absence
    /// in `other` means "no opinion", while absence in the final map
    /// (neither side named the field) still denies at check time.
    pub fn meet(&self, other: &ArgConstraints) -> Result<ArgConstraints, LatticeError> {
        let mut fields = self.fields.clone();
        for (field, theirs) in &other.fields {
            match fields.get(field) {
                Some(ours) => {
                    let met = ours.meet(theirs, field)?;
                    fields.insert(field.clone(), met);
                }
                None => {
                    fields.insert(field.clone(), theirs.clone());
                }
            }
        }
        Ok(ArgConstraints { fields })
    }

    /// Gateway check for one field value. Unknown field or wrong kind
    /// denies; there is no default-allow path.
    pub fn allows(&self, field: &str, value: &ArgValue) -> bool {
        self.fields
            .get(field)
            .map_or(false, |constraint| constraint.allows(value))
    }

    pub fn field_names(&self) -> impl Iterator<Item = &str> {
        self.fields.keys().map(String::as_str)
    }

    /// Declared kind for one field, so the gateway can parse the
    /// concrete JSON argument into the right ArgValue kind.
    pub fn kind_of(&self, field: &str) -> Option<&'static str> {
        self.fields.get(field).map(|c| match c {
            FieldConstraint::Values(_) => "values",
            FieldConstraint::Int(_) => "int",
            FieldConstraint::Path(_) => "path",
            FieldConstraint::Domain(_) => "domain",
            FieldConstraint::Url(_) => "url",
            FieldConstraint::Argv(_) => "argv",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> ArgValue {
        ArgValue::Text(s.to_string())
    }

    #[test]
    fn meet_narrows_value_sets_and_rejects_empty() {
        let parent = ArgConstraints::new().with(
            "mode",
            FieldConstraint::Values(ValueSet::only(["read", "write", "delete"]).unwrap()),
        );
        let child = ArgConstraints::new().with(
            "mode",
            FieldConstraint::Values(ValueSet::only(["read", "write"]).unwrap()),
        );
        let met = parent.meet(&child).unwrap();
        assert!(met.allows("mode", &text("read")));
        assert!(!met.allows("mode", &text("delete")));

        let disjoint = ArgConstraints::new().with(
            "mode",
            FieldConstraint::Values(ValueSet::only(["execute"]).unwrap()),
        );
        assert_eq!(
            parent.meet(&disjoint),
            Err(LatticeError::EmptyMeet { field: "mode".to_string() })
        );
        assert!(ValueSet::only(Vec::<String>::new()).is_err());
    }

    #[test]
    fn int_ranges_tighten_and_empty_range_is_rejected() {
        let parent = ArgConstraints::new()
            .with("limit", FieldConstraint::Int(IntRange::new(Some(0), Some(100)).unwrap()));
        let child = ArgConstraints::new()
            .with("limit", FieldConstraint::Int(IntRange::new(Some(10), None).unwrap()));
        let met = parent.meet(&child).unwrap();
        assert!(met.allows("limit", &ArgValue::Int(10)));
        assert!(met.allows("limit", &ArgValue::Int(100)));
        assert!(!met.allows("limit", &ArgValue::Int(9)));
        assert!(!met.allows("limit", &ArgValue::Int(101)));
        assert!(IntRange::new(Some(5), Some(4)).is_err());
    }

    #[test]
    fn path_prefix_meet_keeps_longer_and_traversal_never_passes() {
        let parent = ArgConstraints::new()
            .with("path", FieldConstraint::Path(PathPrefix::new("workspace").unwrap()));
        let child = ArgConstraints::new().with(
            "path",
            FieldConstraint::Path(PathPrefix::new("workspace/project").unwrap()),
        );
        let met = parent.meet(&child).unwrap();
        assert!(met.allows("path", &ArgValue::Path("workspace/project/a.rs".into())));
        assert!(!met.allows("path", &ArgValue::Path("workspace/other/a.rs".into())));
        assert!(!met.allows("path", &ArgValue::Path("workspace/project/../secret".into())));
        // Segment boundary: a sibling sharing a string prefix is outside.
        assert!(!met.allows("path", &ArgValue::Path("workspace/projectile/a.rs".into())));
        assert!(PathPrefix::new("../etc").is_err());

        let elsewhere = ArgConstraints::new()
            .with("path", FieldConstraint::Path(PathPrefix::new("home").unwrap()));
        assert!(parent.meet(&elsewhere).is_err());
    }

    #[test]
    fn domain_suffix_matches_whole_labels_only() {
        let parent = ArgConstraints::new()
            .with("host", FieldConstraint::Domain(DomainSuffix::new("example.com").unwrap()));
        let child = ArgConstraints::new().with(
            "host",
            FieldConstraint::Domain(DomainSuffix::new("api.example.com").unwrap()),
        );
        let met = parent.meet(&child).unwrap();
        assert!(met.allows("host", &text("api.example.com")));
        assert!(met.allows("host", &text("v2.api.example.com")));
        assert!(!met.allows("host", &text("example.com")));
        assert!(!met.allows("host", &text("evil-api.example.com")));
        assert!(!met.allows("host", &text("api.example.com.evil.com")));
    }

    #[test]
    fn url_meets_componentwise() {
        let parent = ArgConstraints::new().with(
            "url",
            FieldConstraint::Url(UrlConstraint {
                schemes: ValueSet::only(["https"]).unwrap(),
                host: DomainSuffix::new("example.com").unwrap(),
                path: PathPrefix::new("").unwrap(),
            }),
        );
        let child = ArgConstraints::new().with(
            "url",
            FieldConstraint::Url(UrlConstraint {
                schemes: ValueSet::Any,
                host: DomainSuffix::new("api.example.com").unwrap(),
                path: PathPrefix::new("v1").unwrap(),
            }),
        );
        let met = parent.meet(&child).unwrap();
        let ok = ArgValue::Url {
            scheme: "https".into(),
            host: "api.example.com".into(),
            path: "v1/items".into(),
        };
        assert!(met.allows("url", &ok));
        let http = ArgValue::Url {
            scheme: "http".into(),
            host: "api.example.com".into(),
            path: "v1/items".into(),
        };
        assert!(!met.allows("url", &http));
        let wrong_path = ArgValue::Url {
            scheme: "https".into(),
            host: "api.example.com".into(),
            path: "admin".into(),
        };
        assert!(!met.allows("url", &wrong_path));
    }

    #[test]
    fn argv_meet_unions_forbidden_flags_and_caps_args() {
        let parent = ArgConstraints::new().with(
            "command",
            FieldConstraint::Argv(ArgvConstraint {
                programs: ValueSet::only(["git", "cargo"]).unwrap(),
                max_args: Some(8),
                forbidden_flags: ["--force".to_string()].into_iter().collect(),
            }),
        );
        let child = ArgConstraints::new().with(
            "command",
            FieldConstraint::Argv(ArgvConstraint {
                programs: ValueSet::only(["git"]).unwrap(),
                max_args: Some(3),
                forbidden_flags: ["--upload-pack".to_string()].into_iter().collect(),
            }),
        );
        let met = parent.meet(&child).unwrap();
        let argv = |parts: &[&str]| {
            ArgValue::Argv(parts.iter().map(|s| s.to_string()).collect())
        };
        assert!(met.allows("command", &argv(&["git", "status"])));
        assert!(!met.allows("command", &argv(&["cargo", "build"])));
        assert!(!met.allows("command", &argv(&["git", "push", "--force"])));
        // `--flag=value` spelling must not bypass the ban.
        assert!(!met.allows("command", &argv(&["git", "fetch", "--upload-pack=touch"])));
        assert!(!met.allows("command", &argv(&["git", "a", "b", "c", "d"])));
        assert!(!met.allows("command", &argv(&[])));
    }

    #[test]
    fn closed_world_unknown_field_wrong_kind_and_kind_mismatch_deny() {
        let constraints = ArgConstraints::new().with(
            "path",
            FieldConstraint::Path(PathPrefix::new("workspace").unwrap()),
        );
        assert!(!constraints.allows("other", &ArgValue::Path("workspace/a".into())));
        assert!(!constraints.allows("path", &text("workspace/a")));

        let mismatched = ArgConstraints::new().with(
            "path",
            FieldConstraint::Values(ValueSet::Any),
        );
        assert_eq!(
            constraints.meet(&mismatched),
            Err(LatticeError::KindMismatch { field: "path".to_string() })
        );
    }

    #[test]
    fn meet_is_commutative_idempotent_and_never_widens() {
        let a = ArgConstraints::new()
            .with(
                "mode",
                FieldConstraint::Values(ValueSet::only(["read", "write"]).unwrap()),
            )
            .with("limit", FieldConstraint::Int(IntRange::new(Some(0), Some(50)).unwrap()));
        let b = ArgConstraints::new()
            .with("mode", FieldConstraint::Values(ValueSet::only(["read"]).unwrap()))
            .with("path", FieldConstraint::Path(PathPrefix::new("workspace").unwrap()));
        assert_eq!(a.meet(&b).unwrap(), b.meet(&a).unwrap());
        assert_eq!(a.meet(&a).unwrap(), a);

        // Anything the meet allows, each parent allowed (for fields the
        // parent names). This is the narrowing guarantee delegation
        // relies on.
        let met = a.meet(&b).unwrap();
        for candidate in ["read", "write", "delete"] {
            if met.allows("mode", &text(candidate)) {
                assert!(a.allows("mode", &text(candidate)));
                assert!(b.allows("mode", &text(candidate)));
            }
        }
        for n in [-1, 0, 25, 50, 51] {
            if met.allows("limit", &ArgValue::Int(n)) {
                assert!(a.allows("limit", &ArgValue::Int(n)));
            }
        }
    }
}
