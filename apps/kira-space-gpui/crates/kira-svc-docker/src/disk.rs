//! The engine's storage use, from either answer shape of `/system/df`, and the slow measures.

use std::sync::Arc;
use std::time::Duration;

use kira_base::time::iso;
use kira_service::{Ctx, Flight, ServiceError};
use kira_wire::docker::{ContainerSize, DiskCategory, DiskUsage, VolumeDisk};
use serde::Deserialize;
use serde_json::Value;

use crate::engine::{Client, Engine, EngineError, escape};
use crate::raw::{self, ImageRow, VolumeRow};

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Category {
    active_count: i64,
    total_count: i64,
    reclaimable: i64,
    total_size: i64,
    items: Vec<Value>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct ContainerSizeRow {
    size_rw: i64,
    state: String,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct CacheRow {
    size: i64,
    in_use: bool,
    shared: bool,
}

fn category(answer: &Value, key: &str) -> Option<Category> {
    answer.get(key).cloned().and_then(raw::read)
}

fn wire(category: &Category) -> DiskCategory {
    DiskCategory {
        count: category.total_count,
        active: category.active_count,
        size: category.total_size,
        reclaimable: category.reclaimable,
    }
}

fn list<T: serde::de::DeserializeOwned>(answer: &Value, key: &str) -> Vec<T> {
    answer.get(key).cloned().map(raw::rows).unwrap_or_default()
}

fn volume_sizes(rows: &[VolumeRow]) -> Vec<VolumeDisk> {
    let mut sizes: Vec<VolumeDisk> = rows
        .iter()
        .map(|row| {
            let (size, ref_count) = row
                .usage_data
                .map_or((-1, 0), |usage| (usage.size, usage.ref_count));
            VolumeDisk {
                name: row.name.clone(),
                size,
                ref_count,
            }
        })
        .collect();
    // Largest first, then by name.
    sizes.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    sizes
}

/// API 1.52 and later sums each category itself.
fn current(answer: &Value) -> (DiskUsage, Vec<VolumeRow>) {
    let images = category(answer, "ImageUsage").unwrap_or_default();
    let containers = category(answer, "ContainerUsage").unwrap_or_default();
    let volumes = category(answer, "VolumeUsage").unwrap_or_default();
    let cache = category(answer, "BuildCacheUsage").unwrap_or_default();
    let usage = DiskUsage {
        images: wire(&images),
        containers: wire(&containers),
        volumes: wire(&volumes),
        build_cache: wire(&cache),
        ..DiskUsage::default()
    };
    let rows = volumes.items.into_iter().filter_map(raw::read).collect();
    (usage, rows)
}

fn count<T>(rows: &[T]) -> i64 {
    i64::try_from(rows.len()).unwrap_or(i64::MAX)
}

/// Before 1.52 the engine lists items only; the sums are the engine library's.
fn legacy(answer: &Value) -> (DiskUsage, Vec<VolumeRow>) {
    let mut usage = DiskUsage::default();

    let images: Vec<ImageRow> = list(answer, "Images");
    usage.images.count = count(&images);
    usage.images.size = answer
        .get("LayersSize")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    for image in &images {
        if image.containers > 0 {
            usage.images.active += 1;
        } else if image.containers == 0 && image.size != -1 && image.shared_size != -1 {
            usage.images.reclaimable += image.size - image.shared_size;
        }
    }

    let containers: Vec<ContainerSizeRow> = list(answer, "Containers");
    usage.containers.count = count(&containers);
    let mut used = 0;
    for container in &containers {
        usage.containers.size += container.size_rw;
        if matches!(
            container.state.as_str(),
            "running" | "paused" | "restarting"
        ) {
            usage.containers.active += 1;
            used += container.size_rw;
        }
    }
    usage.containers.reclaimable = usage.containers.size - used;

    let cache: Vec<CacheRow> = list(answer, "BuildCache");
    usage.build_cache.count = count(&cache);
    let mut used = 0;
    for record in &cache {
        if !record.shared {
            usage.build_cache.size += record.size;
        }
        if record.in_use {
            usage.build_cache.active += 1;
            if !record.shared {
                used += record.size;
            }
        }
    }
    usage.build_cache.reclaimable = usage.build_cache.size - used;

    let volumes: Vec<VolumeRow> = list(answer, "Volumes");
    usage.volumes.count = count(&volumes);
    let mut used = 0;
    for data in volumes.iter().filter_map(|volume| volume.usage_data) {
        if data.ref_count > 0 {
            usage.volumes.active += 1;
            used += data.size;
        }
        usage.volumes.size += data.size.max(0);
    }
    usage.volumes.reclaimable = usage.volumes.size - used;

    (usage, volumes)
}

/// Without the measuring time and duration, which the caller sets.
pub fn from_answer(answer: &Value) -> DiskUsage {
    let shaped = [
        "ImageUsage",
        "ContainerUsage",
        "VolumeUsage",
        "BuildCacheUsage",
    ];
    let (mut usage, volumes) = if shaped.iter().any(|key| answer.get(key).is_some()) {
        current(answer)
    } else {
        legacy(answer)
    };
    usage.volume_sizes = volume_sizes(&volumes);
    usage.total =
        usage.images.size + usage.containers.size + usage.volumes.size + usage.build_cache.size;
    usage
}

/// The query of a full measure.
pub const PATH: &str =
    "/system/df?type=container&type=image&type=volume&type=build-cache&verbose=1";

/// Of a full measure and of one container's size, both slow.
const MEASURE_TIMEOUT: Duration = Duration::from_secs(120);

/// Measures, one at a time per engine and per container: a second caller gets the first's result.
pub struct Sizes {
    ctx: Ctx,
    engine: Arc<Engine>,
    disk: Flight<String, DiskUsage>,
    containers: Flight<String, ContainerSize>,
}

/// `SizeRw` and `SizeRootFs` of an inspect asked for its size.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Measured {
    size_rw: i64,
    size_root_fs: i64,
}

fn engine_key(client: &Client) -> String {
    let endpoint = client.endpoint();
    format!("{}|{}", endpoint.host, endpoint.context)
}

/// The answer of `path`, with when it was asked and how long it took.
async fn measure(
    ctx: &Ctx,
    client: &Client,
    path: &str,
) -> Result<(Value, String, i64), EngineError> {
    let taken_at = iso(ctx.clock().now().timestamp());
    let start = ctx.clock().instant();
    let answer = tokio::time::timeout(MEASURE_TIMEOUT, client.get_json(path))
        .await
        .map_err(|_| EngineError::Timeout)??;
    let took = ctx.clock().instant().duration_since(start);
    let took = i64::try_from(took.as_millis()).unwrap_or(i64::MAX);
    Ok((answer, taken_at, took))
}

impl Sizes {
    pub fn new(ctx: Ctx, engine: Arc<Engine>) -> Self {
        Self {
            ctx,
            engine,
            disk: Flight::default(),
            containers: Flight::default(),
        }
    }

    pub async fn disk_usage(&self) -> Result<DiskUsage, ServiceError> {
        let client = self.engine.for_call().await?;
        let engine = self.engine.clone();
        let key = engine_key(&client);
        self.disk
            .run(&self.ctx, "docker disk use", key, |ctx| async move {
                let (answer, taken_at, duration_ms) = measure(&ctx, &client, PATH)
                    .await
                    .map_err(|error| engine.failed(&client, error))?;
                Ok(DiskUsage {
                    taken_at,
                    duration_ms,
                    ..from_answer(&answer)
                })
            })
            .await
    }

    pub async fn container_size(&self, id: &str) -> Result<ContainerSize, ServiceError> {
        if id.is_empty() {
            return Err(ServiceError::required("id"));
        }
        let client = self.engine.for_call().await?;
        let engine = self.engine.clone();
        let key = format!("{}|{id}", engine_key(&client));
        let escaped = escape(id, false).map_err(|error| self.engine.failed(&client, error))?;
        self.containers
            .run(&self.ctx, "docker container size", key, |ctx| async move {
                let path = format!("/containers/{escaped}/json?size=1");
                let asked = measure(&ctx, &client, &path).await;
                let (sized, taken_at, duration_ms) = asked
                    .and_then(|(answer, at, took)| Ok((raw::whole::<Measured>(answer)?, at, took)))
                    .map_err(|error| engine.failed(&client, error))?;
                Ok(ContainerSize {
                    size_rw: sized.size_rw,
                    size_root_fs: sized.size_root_fs,
                    taken_at,
                    duration_ms,
                })
            })
            .await
    }
}
