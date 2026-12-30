//! Keeps how a hand holds each grip from one run to the next, because the judge asks for the same grips each time.

/// Span; place, colour and finger of each key; for each pose the numbers as bits, because JSON would round them.
type Kept = Vec<(i32, Vec<(i32, bool, usize)>, Vec<[u64; 19]>)>;

/// Another one if a grip may be held in another way than before.
fn model() -> String {
    crate::version::mark("pose.rs", include_bytes!("../../src/pose.rs"))
}

/// A file that is not there, or of another model of the hand, is as good as empty.
pub fn recall(path: &std::path::Path) {
    let Ok((made_by, kept)) = crate::songs::read::<(String, Kept)>(path) else {
        return;
    };
    if made_by != model() {
        return;
    }
    let pose = |bits: &[u64; 19]| {
        let point = |i: usize| std::array::from_fn(|k| f64::from_bits(bits[3 * i + k]));
        scoregen_core::pose::Pose {
            wrist: point(0),
            tips: std::array::from_fn(|finger| point(1 + finger)),
            joints: f64::from_bits(bits[18]),
        }
    };
    scoregen_core::pose::remember(kept.into_iter().map(|(span, grip, poses)| {
        let touch = |(place, black, finger)| scoregen_core::pose::Touch { place, black, finger };
        let grip = grip.into_iter().map(touch).collect();
        (
            (span, grip),
            std::sync::Arc::new(std::array::from_fn(|i| pose(&poses[i]))),
        )
    }));
}

pub fn keep(path: &std::path::Path) -> std::io::Result<()> {
    let bits = |pose: &scoregen_core::pose::Pose| {
        let points = [[pose.wrist].as_slice(), &pose.tips].concat().concat();
        std::array::from_fn(|i| points.get(i).unwrap_or(&pose.joints).to_bits())
    };
    let known = scoregen_core::pose::known().into_iter();
    let kept: Kept = known
        .map(|((span, grip), poses)| {
            let grip = grip.iter().map(|t| (t.place, t.black, t.finger)).collect();
            (span, grip, poses.iter().map(bits).collect())
        })
        .collect();
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    // Another run may read or write it at the same time.
    let new = path.with_extension(std::process::id().to_string());
    std::fs::write(&new, serde_json::to_vec(&(model(), kept))?)?;
    std::fs::rename(new, path)
}
