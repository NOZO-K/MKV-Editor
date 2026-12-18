//! In-place subtitle editing: planning (what bytes to change) and a crash-safe applier.

mod journal;
mod planner;

pub use journal::{
    apply, apply_with_progress, commit_rewrite, journal_path, recover, tail_path, write_journal, Recovery,
};
pub use planner::{
    human_size, max_data_len, plan, plan_full, plan_retimed, plan_with, Edit, Error, Insert, Level, Op, Options, Patch,
    Plan, Retime, Rewrite,
};
