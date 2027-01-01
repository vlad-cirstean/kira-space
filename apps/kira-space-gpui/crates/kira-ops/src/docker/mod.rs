//! What the Docker lists show, derived from the engine's records.

mod common;
mod containers;
mod detail;
mod disk;
mod edit_diff;
mod edit_form;
mod edit_in_place;
mod edit_parts;
mod edit_recreate;
mod edit_store;
mod edit_view;
mod exec;
mod host;
mod logs;
mod overview;
mod panel;
mod resource;
mod resources;
mod restore;
mod stats;
mod store;
mod unavailable;
mod view;

pub use containers::{
    ContainerFilter, ContainerRow, GroupAction, container_empty, container_rows, is_active,
    port_label, published_ports, shows_origin, state_tone,
};
pub use disk::{DiskRow, VolumeSizes, disk_rows, disk_size_text, volume_sizes};
pub use resources::{
    ImageRow, Listed, image_empty, image_rows, network_empty, network_rows, volume_empty,
    volume_rows,
};

pub use host::DockerHost;
pub use kira_base::digest::short_id;
pub use panel::DockerPanel;
pub use view::DockerView;
