//! The upgrade steps of both databases, from the `.sql` files the Go app also reads.

/// One forward-only step of a schema.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

macro_rules! step {
    ($version:literal, $name:literal, $file:literal) => {
        Step {
            version: $version,
            name: $name,
            sql: include_str!(concat!("../../../../kira-space/internal/", $file)),
        }
    };
}

/// `kira.db`; the first step is the baseline.
pub const KIRA: &[Step] = &[
    step!(
        140,
        "p920_baseline",
        "storage/migrations/0140_p920_baseline.sql"
    ),
    step!(
        141,
        "p916_base_follow",
        "storage/migrations/0141_p916_base_follow.sql"
    ),
    step!(
        142,
        "p920_drop_legacy",
        "storage/migrations/0142_p920_drop_legacy.sql"
    ),
    step!(
        143,
        "p923_drop_review",
        "storage/migrations/0143_p923_drop_review.sql"
    ),
    step!(
        144,
        "r1_event_session_index",
        "storage/migrations/0144_r1_event_session_index.sql"
    ),
    step!(
        145,
        "p929_session_last_message",
        "storage/migrations/0145_p929_session_last_message.sql"
    ),
    step!(
        146,
        "p932_drop_tracked_seen",
        "storage/migrations/0146_p932_drop_tracked_seen.sql"
    ),
    step!(
        147,
        "r1_drop_cr_counts",
        "storage/migrations/0147_r1_drop_cr_counts.sql"
    ),
    step!(
        148,
        "p935_cr_counts",
        "storage/migrations/0148_p935_cr_counts.sql"
    ),
    step!(
        149,
        "p941_drop_review_task_writes",
        "storage/migrations/0149_p941_drop_review_task_writes.sql"
    ),
    step!(
        150,
        "p943_branch_temp",
        "storage/migrations/0150_p943_branch_temp.sql"
    ),
    step!(
        151,
        "p948_last_said_own",
        "storage/migrations/0151_p948_last_said_own.sql"
    ),
    step!(
        152,
        "p972_mcp_held",
        "storage/migrations/0152_p972_mcp_held.sql"
    ),
    step!(
        153,
        "p972_upgrade_hold",
        "storage/migrations/0153_p972_upgrade_hold.sql"
    ),
    step!(
        154,
        "p992_task_status",
        "storage/migrations/0154_p992_task_status.sql"
    ),
    step!(
        155,
        "p996_mail_receipt",
        "storage/migrations/0155_p996_mail_receipt.sql"
    ),
];

/// `review.db`.
pub const REVIEW: &[Step] = &[
    step!(
        8,
        "p557_baseline",
        "gitreview/migrations/0008_p557_baseline.sql"
    ),
    step!(
        9,
        "p998_comment_replies",
        "gitreview/migrations/0009_p998_comment_replies.sql"
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sql_file_is_listed() {
        for (folder, steps) in [("storage", KIRA), ("gitreview", REVIEW)] {
            let dir = format!(
                "{}/../../../kira-space/internal/{folder}/migrations",
                env!("CARGO_MANIFEST_DIR")
            );
            let mut files: Vec<String> = std::fs::read_dir(dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .filter(|name| name.ends_with(".sql"))
                .collect();
            files.sort();
            let listed: Vec<String> = steps
                .iter()
                .map(|step| format!("{:04}_{}.sql", step.version, step.name))
                .collect();
            assert_eq!(listed, files, "{folder}");
        }
    }
}
