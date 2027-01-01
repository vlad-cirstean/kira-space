//! Tags and build contexts against what the Go code made for the same specs
//! (`testdata/images.json`): a differing byte would rebuild every user's images.

use std::collections::BTreeMap;

use kira_svc_hosts::image::{self, Layer, Source};
use kira_svc_hosts::record::ImageSpec;
use serde::Deserialize;

#[derive(Deserialize)]
struct Recorded {
    #[serde(rename = "kiraDevRef")]
    kira_dev_ref: String,
    example: String,
    images: Vec<Image>,
}

#[derive(Deserialize)]
struct Image {
    spec: ImageSpec,
    layers: Vec<RecordedLayer>,
}

#[derive(Deserialize)]
struct RecordedLayer {
    name: String,
    #[serde(rename = "ref")]
    reference: String,
    /// Recorded for every layer built above the base.
    #[serde(default)]
    files: BTreeMap<String, String>,
}

#[test]
fn matches_the_go_recording() {
    let recorded: Recorded =
        serde_json::from_str(include_str!("../testdata/images.json")).expect("recording");
    assert_eq!(image::kira_dev_ref(), recorded.kira_dev_ref);
    assert_eq!(image::example_dockerfile(), recorded.example);
    assert!(recorded.images.len() >= 5);
    for want in recorded.images {
        let got = image::plan(&want.spec).expect("plan");
        assert_eq!(got.len(), want.layers.len(), "{:?}", want.spec);
        for (got, want) in got.iter().zip(&want.layers) {
            assert_eq!((got.name, &got.reference), (&*want.name, &want.reference));
            if want.files.is_empty() {
                continue;
            }
            let Source::Build(files) = &got.source else {
                panic!("{} is not built", want.name);
            };
            let files: BTreeMap<_, _> = files
                .iter()
                .map(|file| (file.name.to_owned(), file.content.clone()))
                .collect();
            assert_eq!(files, want.files);
        }
    }
}

fn refs(base: &str, script: &str) -> Vec<String> {
    let spec = ImageSpec {
        kind: "custom".to_owned(),
        base: base.to_owned(),
        setup_script: script.to_owned(),
    };
    image::plan(&spec)
        .into_iter()
        .flatten()
        .map(|Layer { reference, .. }| reference)
        .collect()
}

#[test]
fn a_changed_input_rebuilds_its_layer_and_those_above() {
    let first = refs("img:1", "apt-get install -y git");
    let script = refs("img:1", "apt-get install -y git curl");
    assert_eq!(first[0], script[0]);
    assert!(first[1] != script[1] && first[2] != script[2]);
    let base = refs("img:2", "apt-get install -y git");
    assert!(first.iter().zip(&base).all(|(a, b)| a != b));
    assert_eq!(refs("img:1", "").len(), 2);
}
