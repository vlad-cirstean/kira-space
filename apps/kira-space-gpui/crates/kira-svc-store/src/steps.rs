//! The upgrade steps of both databases.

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
            sql: include_str!(concat!("../migrations/", $file)),
        }
    };
}

/// The step of `kira.db` that drops the block's tables: from it on, their rows are `data.db`'s.
pub const BLOCK_VERSION: i64 = 156;

/// The newest version of `data.db` the data program knows; a test reads its folder.
pub(crate) const DATA_VERSION: i64 = 1;

/// `kira.db`; the first step is the baseline.
pub const KIRA: &[Step] = &[
    step!(140, "p920_baseline", "kira/0140_p920_baseline.sql"),
    step!(141, "p916_base_follow", "kira/0141_p916_base_follow.sql"),
    step!(142, "p920_drop_legacy", "kira/0142_p920_drop_legacy.sql"),
    step!(143, "p923_drop_review", "kira/0143_p923_drop_review.sql"),
    step!(
        144,
        "r1_event_session_index",
        "kira/0144_r1_event_session_index.sql"
    ),
    step!(
        145,
        "p929_session_last_message",
        "kira/0145_p929_session_last_message.sql"
    ),
    step!(
        146,
        "p932_drop_tracked_seen",
        "kira/0146_p932_drop_tracked_seen.sql"
    ),
    step!(147, "r1_drop_cr_counts", "kira/0147_r1_drop_cr_counts.sql"),
    step!(148, "p935_cr_counts", "kira/0148_p935_cr_counts.sql"),
    step!(
        149,
        "p941_drop_review_task_writes",
        "kira/0149_p941_drop_review_task_writes.sql"
    ),
    step!(150, "p943_branch_temp", "kira/0150_p943_branch_temp.sql"),
    step!(
        151,
        "p948_last_said_own",
        "kira/0151_p948_last_said_own.sql"
    ),
    step!(152, "p972_mcp_held", "kira/0152_p972_mcp_held.sql"),
    step!(153, "p972_upgrade_hold", "kira/0153_p972_upgrade_hold.sql"),
    step!(154, "p992_task_status", "kira/0154_p992_task_status.sql"),
    step!(155, "p996_mail_receipt", "kira/0155_p996_mail_receipt.sql"),
    step!(156, "p1023_block_data", "kira/0156_p1023_block_data.sql"),
];

/// `review.db`.
pub const REVIEW: &[Step] = &[
    step!(8, "p557_baseline", "review/0008_p557_baseline.sql"),
    step!(
        9,
        "p998_comment_replies",
        "review/0009_p998_comment_replies.sql"
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_version_is_the_newest_step_of_the_data_program() {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../kira-space/internal/datastore/migrations"
        );
        let newest = std::fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter_map(|name| name.split_once('_')?.0.parse::<i64>().ok())
            .max();
        assert_eq!(newest, Some(DATA_VERSION));
        assert!(KIRA.iter().any(|step| step.version == BLOCK_VERSION));
    }

    #[test]
    fn every_sql_file_is_listed() {
        for (folder, steps) in [("kira", KIRA), ("review", REVIEW)] {
            let dir = format!("{}/migrations/{folder}", env!("CARGO_MANIFEST_DIR"));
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
