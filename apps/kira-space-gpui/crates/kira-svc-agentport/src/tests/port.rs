use kira_base::sync::lock;
use kira_svc_agentcfg::secrets::SecretStore as _;
use kira_wire::Secret;
use tokio_util::sync::CancellationToken;

use super::rig::Rig;
use crate::error::PortError;
use crate::import::ImportPlan;
use crate::{Port, Preview};

async fn listed(port: &Port) -> Vec<(String, bool)> {
    port.list(&CancellationToken::new())
        .await
        .into_iter()
        .flat_map(|provider| provider.files)
        .map(|file| (file.path, file.exists))
        .collect()
}

/// The shell wins over the app's environment, an empty variable counts as unset, and the winning
/// OpenCode file is the one that exists.
#[tokio::test]
async fn the_listed_files_follow_the_variables_and_what_exists() {
    let rig = Rig::new(vec![("XDG_CONFIG_HOME".into(), "".into())]);
    let moved = rig.home.join("moved");
    lock(&rig.shell).insert("CLAUDE_CONFIG_DIR".to_owned(), moved.clone().into());
    rig.write("moved/CLAUDE.md", "x");
    rig.write(".config/opencode/config.json", "{}");
    let want = [
        ("~/moved/settings.json", false),
        ("~/moved/CLAUDE.md", true),
        ("~/moved/.claude.json", false),
        ("~/.config/opencode/config.json", true),
        ("~/.config/opencode/AGENTS.md", false),
    ];
    let want: Vec<(String, bool)> = want.map(|(p, e)| (p.to_owned(), e)).into();
    assert_eq!(listed(&rig.port).await, want);
}

#[test]
fn a_token_of_the_other_kind_is_expired_and_used_up() {
    let rig = Rig::new(Vec::new());
    let token = rig.port.keep(Preview::Import(Box::<ImportPlan>::default()));
    let token = token.expect("token");
    assert_eq!(
        rig.port.take_export(&token).err(),
        Some(PortError::expired())
    );
    assert_eq!(
        rig.port.take_import(&token).err(),
        Some(PortError::expired())
    );
}

/// The rig's own seams, so that the import and export cases stand on checked ground.
#[test]
fn the_rig_stores_and_refuses_what_it_is_told() {
    let rig = Rig::new(Vec::new());
    assert!(rig.settings.check("env: {A: b}\n").is_ok());
    assert!(rig.settings.check("nope: 1\n").is_err());
    assert_eq!(rig.context.view().text, "");
    *lock(&rig.secrets.refused) = Some("a".to_owned());
    lock(&rig.secrets.unreadable).insert("u".to_owned());
    assert!(rig.secrets.put("a", &Secret("v".to_owned())).is_err());
    assert!(rig.secrets.put("b", &Secret("v".to_owned())).is_ok());
    assert_eq!(rig.secrets.names().expect("names"), ["b", "u"]);
    assert_eq!(lock(&rig.secrets.values).len(), 1);
    assert!(rig.bin.is_dir());
}
