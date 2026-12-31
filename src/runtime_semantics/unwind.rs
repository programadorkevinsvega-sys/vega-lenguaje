use std::collections::BTreeSet;

use super::LifecycleRuntime;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FrameCleanup {
    EndLoan { loan_id: u64 },
    DropLocal { local_id: u32, drop_plan: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UnwindFramePlan {
    pub(crate) frame_id: u64,
    /// Actions are already ordered in reverse acquisition/initialization order.
    pub(crate) cleanup: Vec<FrameCleanup>,
}

impl UnwindFramePlan {
    pub(crate) fn verify(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        let mut loans = BTreeSet::new();
        let mut locals = BTreeSet::new();
        for action in &self.cleanup {
            match action {
                FrameCleanup::EndLoan { loan_id } => {
                    if !loans.insert(*loan_id) {
                        errors.push(format!(
                            "frame {} finaliza dos veces el préstamo {}",
                            self.frame_id, loan_id
                        ));
                    }
                }
                FrameCleanup::DropLocal {
                    local_id,
                    drop_plan,
                } => {
                    if !locals.insert(*local_id) {
                        errors.push(format!(
                            "frame {} destruye dos veces el local {}",
                            self.frame_id, local_id
                        ));
                    }
                    if drop_plan.is_empty() {
                        errors.push(format!(
                            "frame {} destruye local {} sin plan Drop",
                            self.frame_id, local_id
                        ));
                    }
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UnwindPlan {
    /// Frames are ordered from the currently executing frame to its callers.
    pub(crate) frames: Vec<UnwindFramePlan>,
}

impl UnwindPlan {
    pub(crate) fn verify(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        let mut frame_ids = BTreeSet::new();
        for frame in &self.frames {
            if !frame_ids.insert(frame.frame_id) {
                errors.push(format!("frame {} repetido durante unwind", frame.frame_id));
            }
            if let Err(frame_errors) = frame.verify() {
                errors.extend(frame_errors);
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    pub(crate) fn cleanup_sequence(&self) -> Result<Vec<(u64, FrameCleanup)>, Vec<String>> {
        self.verify()?;
        Ok(self
            .frames
            .iter()
            .flat_map(|frame| {
                frame
                    .cleanup
                    .iter()
                    .cloned()
                    .map(move |action| (frame.frame_id, action))
            })
            .collect())
    }
}

pub(crate) fn execute_unwind(
    plan: UnwindPlan,
    runtime: &mut impl LifecycleRuntime,
) -> Result<(), Vec<String>> {
    plan.verify()?;
    for frame in plan.frames {
        for action in frame.cleanup {
            match action {
                FrameCleanup::EndLoan { loan_id } => runtime.end_loan(frame.frame_id, loan_id),
                FrameCleanup::DropLocal {
                    local_id,
                    drop_plan,
                } => {
                    runtime.drop_local(frame.frame_id, local_id, &drop_plan);
                }
            }
        }
    }
    Ok(())
}
