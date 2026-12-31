use bollard::models::ContainerCreateBody;
use bollard::query_parameters::{CreateContainerOptionsBuilder, RemoveContainerOptionsBuilder};
use trial_docker::{Endpoint, Engine};

use super::socket::SOCKET;

pub const IMAGE: &str = "mirror.gcr.io/library/alpine:3.20";

pub async fn local() -> Engine {
    Engine::connect(Endpoint::Unix(SOCKET.into()))
        .await
        .expect("engine")
}

pub async fn start(engine: &Engine, name: &str, cmd: &[&str]) -> String {
    let name = format!("kira-trial-{}-{name}", std::process::id());
    let body = ContainerCreateBody {
        image: Some(IMAGE.into()),
        cmd: Some(cmd.iter().map(|s| (*s).to_owned()).collect()),
        labels: Some([("kira.trial".to_owned(), "p1006".to_owned())].into()),
        ..Default::default()
    };
    engine
        .docker
        .create_container(
            Some(CreateContainerOptionsBuilder::default().name(&name).build()),
            body,
        )
        .await
        .expect("create");
    engine
        .docker
        .start_container(&name, None)
        .await
        .expect("start");
    name
}

pub async fn remove(engine: &Engine, name: &str) {
    engine
        .docker
        .remove_container(
            name,
            Some(RemoveContainerOptionsBuilder::default().force(true).build()),
        )
        .await
        .expect("remove");
}
