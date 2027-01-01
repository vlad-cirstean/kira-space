//! What created a container, from its labels and name.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::path::Path;

pub const COMPOSE_PROJECT: &str = "com.docker.compose.project";
pub const COMPOSE_SERVICE: &str = "com.docker.compose.service";
pub const COMPOSE_DEPENDS_ON: &str = "com.docker.compose.depends_on";
pub const POD_NAME: &str = "io.kubernetes.pod.name";
pub const SWARM_TASK: &str = "com.docker.swarm.task.id";

const DEVCONTAINER: &str = "devcontainer.local_folder";
const TESTCONTAINERS: &str = "org.testcontainers";
const TESTCONTAINERS_SESSION: &str = "org.testcontainers.sessionId";
const KIND_CLUSTER: &str = "io.x-k8s.kind.cluster";
const POD_NAMESPACE: &str = "io.kubernetes.pod.namespace";
const SWARM_SERVICE: &str = "com.docker.swarm.service.name";
const BUILDX_PREFIX: &str = "buildx_buildkit_";

/// The origin and its name; both empty when nothing is recognised. The first match wins.
pub fn origin_of(labels: &BTreeMap<String, String>, name: &str) -> (&'static str, String) {
    let label = |key: &str| labels.get(key).map(String::as_str).unwrap_or_default();
    let folder = label(DEVCONTAINER);
    if !folder.is_empty() {
        let folder = folder.replace('\\', "/");
        let base = Path::new(&folder).file_name().and_then(OsStr::to_str);
        return ("devcontainer", base.unwrap_or_default().to_owned());
    }
    if label(TESTCONTAINERS) == "true" {
        return ("testcontainers", label(TESTCONTAINERS_SESSION).to_owned());
    }
    if !label(KIND_CLUSTER).is_empty() {
        return ("kind", label(KIND_CLUSTER).to_owned());
    }
    if !label(POD_NAME).is_empty() {
        let pod = format!("{}/{}", label(POD_NAMESPACE), label(POD_NAME));
        return ("kubernetes", pod);
    }
    if !label(SWARM_SERVICE).is_empty() {
        return ("swarm", label(SWARM_SERVICE).to_owned());
    }
    if let Some(rest) = name.strip_prefix(BUILDX_PREFIX) {
        return ("buildx", rest.to_owned());
    }
    if !label(COMPOSE_PROJECT).is_empty() {
        return ("compose", label(COMPOSE_PROJECT).to_owned());
    }
    ("", String::new())
}
