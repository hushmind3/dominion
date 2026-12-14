//! Session semantics over a scripted backend: generation-bound refs,
//! re-resolution before acting, pruning + diff, grounding ambiguity,
//! and the Set-of-Marks licence/region/NMS rules.

use dominion_accessibility::som::{
    assign_marks, license_allowed, AccessibilityMarks, Detection, FrameRef, MarkDetector,
    MarkDetectors,
};
use dominion_accessibility::{
    A11yError, AccessibilityBackend, AccessibilitySession, Bounds, ElementAction, ElementNode,
    PermissionStatus, Result, Role,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct FakeBackend {
    tree: Arc<Mutex<Vec<ElementNode>>>,
    performed: Arc<Mutex<Vec<(String, ElementAction)>>>,
}

impl AccessibilityBackend for FakeBackend {
    fn name(&self) -> &'static str {
        "fake"
    }
    fn permission(&mut self) -> PermissionStatus {
        PermissionStatus::Granted
    }
    fn tree(&mut self, _app_filter: Option<&str>) -> Result<Vec<ElementNode>> {
        Ok(self.tree.lock().unwrap().clone())
    }
    fn perform(&mut self, native_id: &str, action: &ElementAction) -> Result<()> {
        self.performed
            .lock()
            .unwrap()
            .push((native_id.to_string(), action.clone()));
        Ok(())
    }
}

fn node(native: &str, role: Role, name: &str, x: i32) -> ElementNode {
    let mut n = ElementNode::leaf(native, role, name);
    n.app = "메모".into();
    n.bounds = Some(Bounds {
        x,
        y: 10,
        width: 80,
        height: 30,
    });
    n
}

fn app_with(children: Vec<ElementNode>) -> Vec<ElementNode> {
    let mut root = ElementNode::leaf("app", Role::Application, "메모");
    root.app = "메모".into();
    let mut window = ElementNode::leaf("win", Role::Window, "문서");
    window.app = "메모".into();
    window.children = children;
    root.children = vec![window];
    vec![root]
}

fn session(tree: Vec<ElementNode>) -> (AccessibilitySession<FakeBackend>, FakeBackend) {
    let backend = FakeBackend {
        tree: Arc::new(Mutex::new(tree)),
        performed: Arc::default(),
    };
    let handle = backend.clone();
    (AccessibilitySession::new(backend), handle)
}

#[test]
fn snapshot_prunes_non_interactive_and_mints_generation_refs() {
    let (mut s, _h) = session(app_with(vec![
        node("b1", Role::Button, "저장", 0),
        node("t1", Role::StaticText, "설명 문구", 100),
        node("t2", Role::StaticText, "", 150),
        node("e1", Role::TextField, "제목", 200),
    ]));
    let snap = s.snapshot(None).unwrap();
    assert_eq!(snap.generation, 1);
    assert_eq!(snap.total_nodes, 6);
    // Named static text stays: it is the state verify-after-act
    // reads. Unnamed static text is still pruned.
    assert_eq!(snap.elements.len(), 3, "named static text kept");
    assert_eq!(snap.elements[0].element_ref.id, "g1:e0");
    assert_eq!(snap.diff.added.len(), 3);
    assert!(snap.estimated_tokens <= 4_000);

    let snap2 = s.snapshot(None).unwrap();
    assert_eq!(snap2.generation, 2);
    assert_eq!(snap2.elements[0].element_ref.id, "g2:e0");
    assert!(snap2.diff.added.is_empty() && snap2.diff.removed.is_empty());
}

#[test]
fn diff_reports_added_removed_and_changed() {
    let (mut s, h) = session(app_with(vec![node("b1", Role::Button, "저장", 0)]));
    s.snapshot(None).unwrap();
    let mut moved = node("b1", Role::Button, "저장", 500);
    moved.enabled = false;
    *h.tree.lock().unwrap() = app_with(vec![moved, node("b2", Role::Button, "취소", 100)]);
    let snap = s.snapshot(None).unwrap();
    assert_eq!(snap.diff.added, vec!["b2".to_string()]);
    assert_eq!(snap.diff.changed, vec!["b1".to_string()]);
    *h.tree.lock().unwrap() = app_with(vec![]);
    let snap = s.snapshot(None).unwrap();
    assert_eq!(snap.diff.removed.len(), 2);
}

#[test]
fn token_cap_truncates_instead_of_dumping_the_tree() {
    let children: Vec<ElementNode> = (0..500)
        .map(|i| node(&format!("b{i}"), Role::Button, &format!("버튼 {i} {}", "긴설명".repeat(10)), i))
        .collect();
    let (mut s, _h) = session(app_with(children));
    let snap = s.snapshot(None).unwrap();
    assert!(snap.truncated > 0);
    assert!(snap.estimated_tokens <= 4_000, "{}", snap.estimated_tokens);
}

#[test]
fn ground_returns_element_id_and_refuses_ties() {
    let (mut s, _h) = session(app_with(vec![
        node("b1", Role::Button, "저장", 0),
        node("b2", Role::Button, "저장", 200),
        node("b3", Role::Button, "취소", 400),
    ]));
    let snap = s.snapshot(None).unwrap();
    let cancel = s.ground(&snap, "취소 버튼").unwrap();
    assert_eq!(cancel.id, "g1:e2");
    assert!(matches!(
        s.ground(&snap, "저장 버튼"),
        Err(A11yError::Ambiguous(_))
    ));
    assert!(matches!(
        s.ground(&snap, "없는 버튼"),
        Err(A11yError::StaleRef(_))
    ));
}

#[test]
fn act_re_resolves_and_refuses_vanished_or_disabled_targets() {
    let (mut s, h) = session(app_with(vec![node("b1", Role::Button, "저장", 0)]));
    let snap = s.snapshot(None).unwrap();
    let reference = snap.elements[0].element_ref.clone();

    // Element moved and got a new native id: identity match still acts,
    // on the *current* native id, never the stale one.
    *h.tree.lock().unwrap() = app_with(vec![node("b9", Role::Button, "저장", 40)]);
    s.act(&reference, &ElementAction::Press).unwrap();
    assert_eq!(
        h.performed.lock().unwrap().as_slice(),
        &[("b9".to_string(), ElementAction::Press)]
    );

    // Vanished: refused, nothing performed.
    *h.tree.lock().unwrap() = app_with(vec![]);
    assert!(matches!(
        s.act(&reference, &ElementAction::Press),
        Err(A11yError::StaleRef(_))
    ));
    assert_eq!(h.performed.lock().unwrap().len(), 1);

    // Disabled: refused.
    let mut disabled = node("b1", Role::Button, "저장", 0);
    disabled.enabled = false;
    *h.tree.lock().unwrap() = app_with(vec![disabled]);
    assert!(matches!(
        s.act(&reference, &ElementAction::Press),
        Err(A11yError::NotActionable(_))
    ));

    // A ref this session never minted: refused.
    let forged = dominion_accessibility::ElementRef {
        generation: 99,
        id: "g99:e0".into(),
    };
    assert!(matches!(
        s.act(&forged, &ElementAction::Press),
        Err(A11yError::StaleRef(_))
    ));
}

#[test]
fn act_refuses_when_re_resolution_is_ambiguous() {
    let (mut s, h) = session(app_with(vec![node("b1", Role::Button, "저장", 0)]));
    let snap = s.snapshot(None).unwrap();
    let reference = snap.elements[0].element_ref.clone();
    // Native id gone, two identical twins appeared overlapping the old spot.
    *h.tree.lock().unwrap() = app_with(vec![
        node("x1", Role::Button, "저장", 0),
        node("x2", Role::Button, "저장", 10),
    ]);
    assert!(matches!(
        s.act(&reference, &ElementAction::Press),
        Err(A11yError::Ambiguous(_))
    ));
    assert!(h.performed.lock().unwrap().is_empty());
}

struct FixedDetector(&'static str);
impl MarkDetector for FixedDetector {
    fn name(&self) -> &'static str {
        "fixed"
    }
    fn license(&self) -> &'static str {
        self.0
    }
    fn detect(&mut self, _f: &FrameRef, _r: Bounds) -> Result<Vec<Detection>> {
        Ok(vec![])
    }
}

#[test]
fn som_license_gate_rejects_agpl_and_unknown() {
    assert!(license_allowed("Apache-2.0"));
    assert!(license_allowed("MIT"));
    assert!(!license_allowed("AGPL-3.0"));
    assert!(!license_allowed("unknown"));
    let mut registry = MarkDetectors::new();
    assert!(registry.register(Box::new(FixedDetector("AGPL-3.0"))).is_err());
    assert!(registry.register(Box::new(FixedDetector("MIT"))).is_ok());
}

#[test]
fn som_requires_a_crop_and_numbers_after_nms() {
    let frame = FrameRef {
        width: 1920,
        height: 1080,
        source: "test".into(),
    };
    let mut registry = MarkDetectors::new();
    registry
        .register(Box::new(FixedDetector("Apache-2.0")))
        .unwrap();
    // Full-screen single shot: refused.
    assert!(registry
        .mark(
            &frame,
            Bounds { x: 0, y: 0, width: 1920, height: 1080 },
            1
        )
        .is_err());

    let region = Bounds { x: 0, y: 0, width: 800, height: 600 };
    let detections = vec![
        Detection {
            label: "저장".into(),
            bounds: Bounds { x: 10, y: 10, width: 80, height: 30 },
            confidence: 0.9,
            element_id: None,
        },
        // Overlapping duplicate: NMS drops the weaker one.
        Detection {
            label: "저장 중복".into(),
            bounds: Bounds { x: 12, y: 11, width: 80, height: 30 },
            confidence: 0.6,
            element_id: None,
        },
        // Below confidence floor.
        Detection {
            label: "희미".into(),
            bounds: Bounds { x: 300, y: 10, width: 80, height: 30 },
            confidence: 0.1,
            element_id: None,
        },
        Detection {
            label: "취소".into(),
            bounds: Bounds { x: 200, y: 10, width: 80, height: 30 },
            confidence: 0.8,
            element_id: Some("g1:e1".into()),
        },
    ];
    let set = assign_marks(detections, region, 7);
    assert_eq!(set.marks.len(), 2);
    assert_eq!(set.dropped, 2);
    assert_eq!(set.marks[0].element_id, "som:g7:m1");
    assert_eq!(set.marks[0].label, "저장");
    assert_eq!(set.resolve(2).unwrap().backing_element_id.as_deref(), Some("g1:e1"));
    assert!(set.resolve(3).is_err());
}

#[test]
fn som_accessibility_marks_are_backed_by_element_ids() {
    let (mut s, _h) = session(app_with(vec![
        node("b1", Role::Button, "저장", 10),
        node("b2", Role::Button, "취소", 200),
        node("b3", Role::Button, "화면밖", 5000),
    ]));
    let snap = s.snapshot(None).unwrap();
    let mut registry = MarkDetectors::new();
    registry
        .register(Box::new(AccessibilityMarks::new(snap)))
        .unwrap();
    let frame = FrameRef {
        width: 1920,
        height: 1080,
        source: "test".into(),
    };
    let set = registry
        .mark(&frame, Bounds { x: 0, y: 0, width: 800, height: 600 }, 1)
        .unwrap();
    assert_eq!(set.marks.len(), 2, "out-of-crop element excluded");
    assert!(set
        .marks
        .iter()
        .all(|m| m.backing_element_id.is_some()));
}
