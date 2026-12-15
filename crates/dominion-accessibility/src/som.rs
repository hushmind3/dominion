//! Set-of-Marks (ladder step 4) detector interface.
//!
//! Blueprint §2.7: vision steps never ground on a single full-screen
//! shot — a candidate region is cropped, marks are numbered inside the
//! crop, and the grounder answers with a mark's element id, not pixels.
//! OmniParser's icon detector is AGPL and must not enter the core, so
//! detectors plug in behind [`MarkDetector`] and registration enforces
//! the licence gate. The detector that ships today derives marks from
//! the accessibility snapshot itself ([`AccessibilityMarks`]); a local
//! vision model (UI-TARS-class, licence-checked) can register later
//! without changing call sites.

use crate::{A11yError, Bounds, Result, Snapshot};
use serde::{Deserialize, Serialize};

/// One captured frame the detector may look at. Pixels stay with the
/// capture layer; this crate only needs geometry and provenance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameRef {
    pub width: u32,
    pub height: u32,
    /// Capture provenance, e.g. "desktop:capture" or a file path.
    pub source: String,
}

/// One raw detection inside the crop region, in frame coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Detection {
    pub label: String,
    pub bounds: Bounds,
    /// 0.0..=1.0
    pub confidence: f64,
    /// Accessibility element id when the detection came from the tree.
    pub element_id: Option<String>,
}

pub trait MarkDetector: Send {
    fn name(&self) -> &'static str;
    /// SPDX-ish licence of the detector *and its weights*. Checked at
    /// registration; copyleft or unknown is refused.
    fn license(&self) -> &'static str;
    fn detect(&mut self, frame: &FrameRef, region: Bounds) -> Result<Vec<Detection>>;
}

const ALLOWED_LICENSES: &[&str] = &[
    "MIT",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "MPL-2.0",
];

/// Licence gate (blueprint §2.7 + stage H registry rule: unknown = red).
pub fn license_allowed(license: &str) -> bool {
    ALLOWED_LICENSES
        .iter()
        .any(|allowed| license.eq_ignore_ascii_case(allowed))
}

/// A numbered mark inside a crop. `element_id` is what the grounder
/// returns; `center` is for the input layer only, after re-resolution.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub number: u32,
    pub element_id: String,
    pub label: String,
    pub bounds: Bounds,
    pub center: (i32, i32),
    pub confidence: f64,
    /// Set when this mark is backed by an accessibility element; acting
    /// then goes through the session's re-resolution, not coordinates.
    pub backing_element_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarkSet {
    pub generation: u64,
    pub region: Bounds,
    pub marks: Vec<Mark>,
    /// Detections dropped by confidence / overlap / cap.
    pub dropped: usize,
}

pub const MAX_MARKS: usize = 64;
pub const MIN_CONFIDENCE: f64 = 0.35;
pub const NMS_IOU_THRESHOLD: f64 = 0.5;

/// Registry of detectors with the licence gate applied once, at
/// registration, instead of at every grounding call.
pub struct MarkDetectors {
    detectors: Vec<Box<dyn MarkDetector>>,
}

impl Default for MarkDetectors {
    fn default() -> Self {
        Self::new()
    }
}

impl MarkDetectors {
    pub fn new() -> Self {
        MarkDetectors { detectors: Vec::new() }
    }

    pub fn register(&mut self, detector: Box<dyn MarkDetector>) -> Result<()> {
        if !license_allowed(detector.license()) {
            return Err(A11yError::NotActionable(format!(
                "검출기 '{}'의 라이선스({})는 코어에 넣을 수 없습니다. AGPL 검출기는 구조만 차용합니다.",
                detector.name(),
                detector.license()
            )));
        }
        self.detectors.push(detector);
        Ok(())
    }

    pub fn names(&self) -> Vec<&'static str> {
        self.detectors.iter().map(|d| d.name()).collect()
    }

    /// Run the first registered detector over a cropped region and
    /// number the surviving detections. The region must be a real crop:
    /// inside the frame and smaller than it (full-screen single-shot
    /// grounding is the measured failure mode).
    pub fn mark(
        &mut self,
        frame: &FrameRef,
        region: Bounds,
        generation: u64,
    ) -> Result<MarkSet> {
        validate_region(frame, region)?;
        let detector = self.detectors.first_mut().ok_or_else(|| {
            A11yError::Unavailable(
                "등록된 Set-of-Marks 검출기가 없습니다. 접근성 단계로 강등하거나 사람이 넘겨받아야 합니다."
                    .into(),
            )
        })?;
        let detections = detector.detect(frame, region)?;
        Ok(assign_marks(detections, region, generation))
    }
}

pub fn validate_region(frame: &FrameRef, region: Bounds) -> Result<()> {
    if region.width == 0 || region.height == 0 {
        return Err(A11yError::NotActionable(
            "후보 영역이 비어 있습니다. 영역을 잘라 확대한 뒤 위치를 정해야 합니다.".into(),
        ));
    }
    let frame_bounds = Bounds {
        x: 0,
        y: 0,
        width: frame.width,
        height: frame.height,
    };
    if !frame_bounds.contains(&region) {
        return Err(A11yError::NotActionable(
            "후보 영역이 화면 밖으로 나갑니다.".into(),
        ));
    }
    if region.area() >= frame_bounds.area() {
        return Err(A11yError::NotActionable(
            "전체 화면 한 장으로 위치를 정하는 것은 금지입니다. 후보 영역을 잘라야 합니다.".into(),
        ));
    }
    Ok(())
}

/// Confidence filter + non-max suppression + numbering. Pure function so
/// every detector gets identical mark semantics.
pub fn assign_marks(detections: Vec<Detection>, region: Bounds, generation: u64) -> MarkSet {
    let total = detections.len();
    let mut kept: Vec<Detection> = detections
        .into_iter()
        .filter(|d| d.confidence >= MIN_CONFIDENCE && region.contains(&d.bounds))
        .collect();
    kept.sort_by(|a, b| {
        b.confidence
            .partial_cmp(&a.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut selected: Vec<Detection> = Vec::new();
    for detection in kept {
        if selected.len() >= MAX_MARKS {
            break;
        }
        if selected
            .iter()
            .any(|s: &Detection| s.bounds.iou(&detection.bounds) >= NMS_IOU_THRESHOLD)
        {
            continue;
        }
        selected.push(detection);
    }
    // Number in reading order (top-to-bottom, left-to-right) so the
    // overlay a human/model sees is stable regardless of confidence.
    selected.sort_by_key(|d| (d.bounds.y, d.bounds.x));
    let marks = selected
        .into_iter()
        .enumerate()
        .map(|(i, d)| Mark {
            number: i as u32 + 1,
            element_id: format!("som:g{generation}:m{}", i + 1),
            label: d.label,
            center: d.bounds.center(),
            bounds: d.bounds,
            confidence: d.confidence,
            backing_element_id: d.element_id,
        })
        .collect::<Vec<_>>();
    MarkSet {
        generation,
        region,
        dropped: total - marks.len(),
        marks,
    }
}

impl MarkSet {
    /// Resolve a grounder's mark number to the mark. A number outside
    /// the set is a grounding failure, not a coordinate fallback.
    pub fn resolve(&self, number: u32) -> Result<&Mark> {
        self.marks
            .iter()
            .find(|m| m.number == number)
            .ok_or_else(|| {
                A11yError::StaleRef(format!(
                    "{number}번 마크가 없습니다. 마크는 1..={}번까지입니다.",
                    self.marks.len()
                ))
            })
    }
}

/// Detector backed by an accessibility snapshot: marks are the pruned
/// interactive elements inside the crop, each backed by its element id.
/// This is the hybrid path — vision confirms, accessibility acts.
pub struct AccessibilityMarks {
    snapshot: Snapshot,
}

impl AccessibilityMarks {
    pub fn new(snapshot: Snapshot) -> Self {
        AccessibilityMarks { snapshot }
    }
}

impl MarkDetector for AccessibilityMarks {
    fn name(&self) -> &'static str {
        "accessibility-marks"
    }
    fn license(&self) -> &'static str {
        "MIT"
    }
    fn detect(&mut self, _frame: &FrameRef, region: Bounds) -> Result<Vec<Detection>> {
        Ok(self
            .snapshot
            .elements
            .iter()
            .filter(|el| el.enabled)
            .filter_map(|el| {
                el.bounds.map(|bounds| Detection {
                    label: if el.name.is_empty() {
                        el.role.as_str().to_string()
                    } else {
                        el.name.clone()
                    },
                    bounds,
                    confidence: 1.0,
                    element_id: Some(el.element_ref.id.clone()),
                })
            })
            .filter(|d| region.contains(&d.bounds))
            .collect())
    }
}
